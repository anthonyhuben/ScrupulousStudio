mod import_debug;
mod mcp;
mod story_analysis;

use scrupulous_studio_doc::{
    Document, Element, MAX_FILE_BYTES, MAX_PARAGRAPHS, Paragraph, Scene, SceneThreeAct,
    StoryEmbryo, TextStyle,
};
use scrupulous_studio_engine::{Command, Session};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const HELP: &str = "Scrupulous CLI 0.4\n\nUsage:\n  scrupulous-studio-cli sample OUTPUT.{scrupulous,scrupule,fountain,fdx,abw,fadein,trelby,markdown,pdf,html,dita,tex,typ,adoc,rtf,epub,fb2,xml}\n  scrupulous-studio-cli new OUTPUT.{fdx,fadein,trelby,scrupulous}\n  scrupulous-studio-cli project-sample OUTPUT.scrupulous-project\n  scrupulous-studio-cli project-inspect INPUT.scrupulous-project\n  scrupulous-studio-cli schedule INPUT OUTPUT.csv\n  scrupulous-studio-cli breakdown INPUT OUTPUT.csv\n  scrupulous-studio-cli convert INPUT OUTPUT [--from FORMAT] [--to FORMAT] [--recalculate-fdx-scenes]\n  scrupulous-studio-cli convert -i INPUT -o OUTPUT [--from FORMAT] [--to FORMAT]\n  scrupulous-studio-cli pdf-to-fountain INPUT_DIR OUTPUT_DIR\n  scrupulous-studio-cli export-animated INPUT OUTPUT_DIR [--wpm N] [--base-pause SECONDS] [--theme auto|light|dark] [--lang BCP47] [--srt]\n  scrupulous-studio-cli diagnose-imports INPUT...\n  scrupulous-studio-cli import-debug formats\n  scrupulous-studio-cli import-debug probe [--mode path|content|adaptive|all] [--as ADAPTER]... [--details] [--fail-on-error] INPUT...\n  scrupulous-studio-cli import-debug compare [--mode path|content|adaptive] [--before-as ADAPTER] [--after-as ADAPTER] [--include-text] [--fail-on-diff] BEFORE AFTER\n  scrupulous-studio-cli import-debug pdf-audit [--anonymous] [--issues-only] [--fail-on-error] INPUT...\n  scrupulous-studio-cli import-debug fdx INPUT...\n  scrupulous-studio-cli import-debug fdx-compare BEFORE AFTER\n  scrupulous-studio-cli import-debug fdx-roundtrip INPUT [--native-intermediate] [--recalculate-fdx-scenes]\n  scrupulous-studio-cli import-debug highland INPUT...\n  scrupulous-studio-cli import-debug highland-compare BEFORE AFTER\n  scrupulous-studio-cli pdf-debug INPUT.pdf OUTPUT.jsonl [--page N | --pages N[,N-M]...] [--focused-pages]\n  scrupulous-studio-cli pdf-import-debugging INPUT.pdf OUTPUT.jsonl [--page N | --pages N[,N-M]...] [--focused-pages]\n  scrupulous-studio-cli pdf-import-debugging analyze DEBUG.jsonl [--page N | --pages N[,N-M]...] [--stage STAGE] [--format markdown|json|text]\n  scrupulous-studio-cli pdf-import-debugging compare BEFORE.jsonl AFTER.jsonl [--page N | --pages N[,N-M]...] [--stage STAGE] [--format markdown|json|text]\n  scrupulous-studio-cli pdf-import-debugging extract-images DEBUG.jsonl OUTPUT_DIR [--page N | --pages N[,N-M]...] [--ocr-only]\n  scrupulous-studio-cli inspect INPUT\n  scrupulous-studio-cli mcp --help\n  scrupulous-studio-cli screenplay metadata|paragraphs|dialogue|notes|beats|production|schedule|pages INPUT [ARGUMENTS.json|-|OPTIONS]\n    Lists accept --offset N --limit N. Filter paragraphs with --kind KIND --query TEXT --paragraph-id ID --text-offset N --text-limit N, dialogue with --character NAME --include-omitted, and notes with --resolved true|false. Use --scene-id ID for paragraphs, dialogue, notes, beats or production.\n  scrupulous-studio-cli screenplay search INPUT QUERY [--offset N] [--limit N]\n  scrupulous-studio-cli screenplay compare BEFORE AFTER [--match-by heading|id] [--offset N] [--limit N]\n  scrupulous-studio-cli screenplay analyze INPUT [--section summary|scenes|characters|issues] [--offset N] [--limit N]\n  scrupulous-studio-cli screenplay revision-schema\n  scrupulous-studio-cli screenplay preview-revision INPUT PROPOSAL.json|-\n  scrupulous-studio-cli screenplay apply-revision INPUT OUTPUT PROPOSAL.json|-\n  scrupulous-studio-cli screenplay schema\n  scrupulous-studio-cli screenplay write OUTPUT.scrupulous [INPUT|-] [--format auto|fountain|scruple|json]\n  scrupulous-studio-cli screenplay inspect INPUT.scrupulous [--format json|fountain|scruple]\n  scrupulous-studio-cli screenplay outline INPUT.scrupulous [--format json|text]\n  scrupulous-studio-cli screenplay scene INPUT.scrupulous SCENE_HEADING_ID [--format json|fountain|scruple]\n  scrupulous-studio-cli screenplay append INPUT.scrupulous OUTPUT.scrupulous [DRAFT|-] [--format auto|fountain|scruple|json]\n  scrupulous-studio-cli screenplay story-plan INPUT.scrupulous\n  scrupulous-studio-cli screenplay story-plan-schema\n  scrupulous-studio-cli screenplay apply-story-plan INPUT.scrupulous OUTPUT.scrupulous PLAN.json|-\n  scrupulous-studio-cli screenplay plan INPUT.scrupulous SCENE_HEADING_ID\n  scrupulous-studio-cli screenplay plan-schema\n  scrupulous-studio-cli screenplay apply-plan INPUT.scrupulous OUTPUT.scrupulous PLAN.json|-\n  scrupulous-studio-cli text INPUT\n  scrupulous-studio-cli layout INPUT\n  scrupulous-studio-cli validate INPUT\n  scrupulous-studio-cli commands\n  scrupulous-studio-cli run INPUT OUTPUT COMMANDS.jsonl\n  scrupulous-studio-cli run INPUT OUTPUT -  (read commands from stdin)\n\nFor convert, use - as INPUT or OUTPUT for stdin/stdout. --to FORMAT is required for stdout; --from FORMAT is optional when stdin content can be detected. Format names or extensions are accepted (for example fdx, final-draft-11, final-draft-12, final-draft-13, final-draft-12-native, final-draft-13-native, abw, fountain, simplified-fountain, scruple, srt, vtt, ass, ssa, pdf, png, cbz, zip-webp, zip-png, zip-jpeg, zip-svg, osf, scheduling, markdown, tex, typst, adoc, docx, plain-text, dita). PNG output writes one file per document page; CBZ output packages lossy WebP page images at quality 90; zip-webp, zip-png, zip-jpeg and zip-svg create ZIPs with one image per page (up to 999 pages).\n\ndiagnose-imports accepts one or more files (shell globs work) and writes per-file sizes and limits, metadata, structured FDX import issues, PDF text/image extraction coverage, decoded-text quality, screenplay element counts, quality warnings, likely PDF importer issues with suggested source files, and aggregate totals as JSON. FDX conversion portability warnings are written to stderr.\n\npdf-to-fountain imports every top-level PDF in INPUT_DIR and writes a same-named .fountain file in OUTPUT_DIR. If the cover title is missing or does not match the filename, it uses the filename title. It continues after failures, reports each result, and exits with an error if any file could not be converted. Desktop builds also use pdftoppm, when installed, to OCR pages whose text is drawn as vector outlines.\n\npdf-debug imports the full PDF for screenplay context. When --page or --pages is supplied, the JSONL retains detailed page evidence only for those one-based pages (ranges are inclusive). Add --focused-pages to stop after the last requested page and save a partial bundle without waiting for OCR on the rest of a long scan.\nUse pdf-import-debugging analyze to inspect a saved bundle, compare to diff two imports, or extract-images to write selected source/OCR rasters. analyze supports --stage, --include-images, and --include-xml; compare supports --changes-only and --fail-on-diff.\n\nCommands are JSON objects, e.g. {\"command\":\"insert\",\"after\":null,\"kind\":\"SceneHeading\",\"text\":\"INT. LAB - DAY\"}.\nPositions use Unicode scalar offsets. See docs/commands.md.\n\nThe screenplay commands accept Fountain, Scruple, or structured JSON drafts. Use `screenplay schema` for the JSON shape; `screenplay write` reads stdin when INPUT is omitted or `-`. `screenplay inspect` emits ordered paragraphs with stable IDs as JSON, Fountain text with `--format fountain`, or labeled Scruple text with `--format scruple`. See docs/ai-authoring.md.";
const SCREENPLAY_HELP: &str = "Scrupulous AI screenplay tools\n\nUsage:\n  scrupulous-studio-cli screenplay metadata|paragraphs|dialogue|notes|beats|production|schedule|pages INPUT [ARGUMENTS.json|-|OPTIONS]\n    Lists accept --offset N --limit N. Filter paragraphs with --kind KIND --query TEXT --paragraph-id ID --text-offset N --text-limit N, dialogue with --character NAME --include-omitted, and notes with --resolved true|false. Use --scene-id ID for paragraphs, dialogue, notes, beats or production.\n  scrupulous-studio-cli screenplay search INPUT QUERY [--offset N] [--limit N]\n  scrupulous-studio-cli screenplay compare BEFORE AFTER [--match-by heading|id] [--offset N] [--limit N]\n  scrupulous-studio-cli screenplay analyze INPUT [--section summary|scenes|characters|issues] [--offset N] [--limit N]\n  scrupulous-studio-cli screenplay revision-schema\n  scrupulous-studio-cli screenplay preview-revision INPUT PROPOSAL.json|-\n  scrupulous-studio-cli screenplay apply-revision INPUT OUTPUT PROPOSAL.json|-\n  scrupulous-studio-cli screenplay schema\n  scrupulous-studio-cli screenplay write OUTPUT.scrupulous [INPUT|-] [--format auto|fountain|scruple|json]\n  scrupulous-studio-cli screenplay inspect INPUT.scrupulous [--format json|fountain|scruple]\n  scrupulous-studio-cli screenplay outline INPUT.scrupulous [--format json|text]\n  scrupulous-studio-cli screenplay scene INPUT.scrupulous SCENE_HEADING_ID [--format json|fountain|scruple]\n  scrupulous-studio-cli screenplay append INPUT.scrupulous OUTPUT.scrupulous [DRAFT|-] [--format auto|fountain|scruple|json]\n  scrupulous-studio-cli screenplay story-plan INPUT.scrupulous\n  scrupulous-studio-cli screenplay story-plan-schema\n  scrupulous-studio-cli screenplay apply-story-plan INPUT.scrupulous OUTPUT.scrupulous PLAN.json|-\n  scrupulous-studio-cli screenplay plan INPUT.scrupulous SCENE_HEADING_ID\n  scrupulous-studio-cli screenplay plan-schema\n  scrupulous-studio-cli screenplay apply-plan INPUT.scrupulous OUTPUT.scrupulous PLAN.json|-\n\nStory-plan returns the screenplay outline and requires all eight Story Embryo plot points. Apply-story-plan validates and stores them on the screenplay. Complete it before scene planning. Plan then returns scene context and a strict response template; apply-plan stores the scene beats. See docs/ai-authoring.md.\n";

fn arg(args: &[String], i: usize) -> Result<&str, Box<dyn std::error::Error>> {
    args.get(i)
        .map(String::as_str)
        .ok_or_else(|| format!("Missing argument.\n{HELP}").into())
}

fn parse_pdf_page_selection(
    args: &[String],
    source_page_count: usize,
) -> Result<Option<Vec<usize>>, String> {
    let mut selected = std::collections::BTreeSet::new();
    let mut i = 0;
    while i < args.len() {
        let argument = args[i].as_str();
        let (option, value, consumed) = if matches!(argument, "--page" | "--pages") {
            let value = args
                .get(i + 1)
                .ok_or_else(|| format!("Missing page number or range after {argument}"))?;
            (argument, value.as_str(), 2)
        } else if let Some(value) = argument.strip_prefix("--page=") {
            ("--page", value, 1)
        } else if let Some(value) = argument.strip_prefix("--pages=") {
            ("--pages", value, 1)
        } else {
            return Err(format!("Unknown PDF debug option '{argument}'"));
        };

        for entry in value.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                return Err(format!("Empty page entry in {option} {value:?}"));
            }
            let (first, last) = if let Some((first, last)) = entry.split_once('-') {
                if last.contains('-') {
                    return Err(format!("Invalid page range '{entry}'"));
                }
                (parse_page_number(first)?, parse_page_number(last)?)
            } else {
                let page = parse_page_number(entry)?;
                (page, page)
            };
            if first > last {
                return Err(format!("Invalid descending page range '{entry}'"));
            }
            if last > source_page_count {
                return Err(format!(
                    "Selected PDF page {last} exceeds the source page count {source_page_count}"
                ));
            }
            selected.extend(first..=last);
        }
        i += consumed;
    }

    Ok((!selected.is_empty()).then(|| selected.into_iter().collect()))
}

fn parse_page_number(value: &str) -> Result<usize, String> {
    let page = value
        .trim()
        .parse::<usize>()
        .map_err(|_| format!("Invalid PDF page number '{value}'"))?;
    if page == 0 {
        return Err("PDF page numbers start at 1".into());
    }
    Ok(page)
}

#[derive(Clone, Debug)]
struct PdfDebugCommandOptions {
    pages: Option<Vec<usize>>,
    stages: BTreeSet<String>,
    format: String,
    output: String,
    include_images: bool,
    include_xml: bool,
    changes_only: bool,
    fail_on_diff: bool,
    ocr_only: bool,
}

const PDF_DEBUG_STAGES: [&str; 6] = [
    "pdf-text",
    "ocr",
    "extracted",
    "layout",
    "elements",
    "observations",
];

fn parse_pdf_debug_command_options(
    args: &[String],
    source_page_count: usize,
) -> Result<PdfDebugCommandOptions, String> {
    let mut page_args = Vec::new();
    let mut stages = BTreeSet::new();
    let mut format = "markdown".to_owned();
    let mut output = "-".to_owned();
    let mut include_images = false;
    let mut include_xml = false;
    let mut changes_only = false;
    let mut fail_on_diff = false;
    let mut ocr_only = false;
    let mut i = 0;
    while i < args.len() {
        let argument = args[i].as_str();
        if matches!(argument, "--page" | "--pages") {
            page_args.push(argument.to_owned());
            page_args.push(
                args.get(i + 1)
                    .ok_or_else(|| format!("Missing value after {argument}"))?
                    .clone(),
            );
            i += 2;
            continue;
        }
        if let Some(value) = argument.strip_prefix("--page=") {
            page_args.push("--page".into());
            page_args.push(value.into());
        } else if let Some(value) = argument.strip_prefix("--pages=") {
            page_args.push("--pages".into());
            page_args.push(value.into());
        } else if argument == "--stage" {
            let value = args
                .get(i + 1)
                .ok_or_else(|| "Missing value after --stage".to_owned())?;
            add_pdf_debug_stages(value, &mut stages)?;
            i += 2;
            continue;
        } else if let Some(value) = argument.strip_prefix("--stage=") {
            add_pdf_debug_stages(value, &mut stages)?;
        } else if argument == "--format" {
            format = args
                .get(i + 1)
                .ok_or_else(|| "Missing value after --format".to_owned())?
                .clone();
            i += 2;
            continue;
        } else if let Some(value) = argument.strip_prefix("--format=") {
            format = value.to_owned();
        } else if argument == "--output" || argument == "-o" {
            output = args
                .get(i + 1)
                .ok_or_else(|| format!("Missing value after {argument}"))?
                .clone();
            i += 2;
            continue;
        } else if let Some(value) = argument
            .strip_prefix("--output=")
            .or_else(|| argument.strip_prefix("-o="))
        {
            output = value.to_owned();
        } else if argument == "--include-images" {
            include_images = true;
        } else if argument == "--include-xml" {
            include_xml = true;
        } else if argument == "--changes-only" {
            changes_only = true;
        } else if argument == "--fail-on-diff" {
            fail_on_diff = true;
        } else if argument == "--ocr-only" {
            ocr_only = true;
        } else {
            return Err(format!("Unknown PDF import debugging option '{argument}'"));
        }
        i += 1;
    }

    let format = format_token(&format);
    let format = match format.as_str() {
        "md" | "markdown" => "markdown".to_owned(),
        "text" | "txt" => "text".to_owned(),
        "json" => "json".to_owned(),
        _ => {
            return Err(format!(
                "Unsupported PDF debugging output format '{format}'"
            ));
        }
    };
    if stages.contains("all") {
        stages = PDF_DEBUG_STAGES
            .iter()
            .map(|stage| (*stage).to_owned())
            .collect();
    } else if stages.is_empty() {
        stages = PDF_DEBUG_STAGES
            .iter()
            .map(|stage| (*stage).to_owned())
            .collect();
    }
    let pages = parse_pdf_page_selection(&page_args, source_page_count)?;
    Ok(PdfDebugCommandOptions {
        pages,
        stages,
        format,
        output,
        include_images,
        include_xml,
        changes_only,
        fail_on_diff,
        ocr_only,
    })
}

fn add_pdf_debug_stages(value: &str, stages: &mut BTreeSet<String>) -> Result<(), String> {
    for stage in value
        .split(',')
        .map(|stage| stage.trim().to_ascii_lowercase())
    {
        let canonical = match stage.as_str() {
            "pdf" | "pdf-text" | "text-layer" => "pdf-text",
            "ocr" | "recognized" => "ocr",
            "extracted" | "merged" => "extracted",
            "layout" | "layout-ready" => "layout",
            "elements" | "screenplay" | "xml" => "elements",
            "observations" | "trace" => "observations",
            "all" => "all",
            _ => return Err(format!("Unknown PDF import debugging stage '{stage}'")),
        };
        stages.insert(canonical.to_owned());
    }
    Ok(())
}

fn pdf_debug_source_page_count(bundle: &scrupulous_switcher::pdf_debug::PdfDebugBundle) -> usize {
    bundle
        .page_selection
        .as_ref()
        .map(|selection| selection.source_page_count)
        .or_else(|| {
            scrupulous_switcher::pdf_debug::decode_source_pdf(bundle)
                .ok()
                .and_then(|bytes| scrupulous_switcher::pdf_import::page_count(&bytes))
        })
        .or_else(|| bundle.pages.iter().map(|page| page.page_number).max())
        .unwrap_or(0)
}

fn write_pdf_debug_output(
    input_paths: &[&Path],
    output: &str,
    content: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    if output == "-" {
        io::stdout().lock().write_all(content)?;
        return Ok(());
    }
    let output_path = Path::new(output);
    if input_paths.iter().any(|input| {
        input
            .canonicalize()
            .ok()
            .is_some_and(|input| output_path.canonicalize().ok().as_ref() == Some(&input))
    }) {
        return Err("PDF debugging output must differ from every input file".into());
    }
    scrupulous_studio_engine::io::atomic_write(output_path, content)?;
    Ok(())
}

fn pdf_import_debugging_analyze(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = Path::new(arg(args, 0)?);
    let bytes = bounded_read(
        input,
        scrupulous_switcher::pdf_debug::MAX_PDF_DEBUG_BUNDLE_BYTES,
    )?;
    let mut bundle = scrupulous_switcher::pdf_debug::read_bundle(&bytes)?;
    let source_page_count = pdf_debug_source_page_count(&bundle);
    let options = parse_pdf_debug_command_options(&args[1..], source_page_count)?;
    if options.include_images && options.format != "json" {
        return Err("--include-images requires --format json".into());
    }
    if options.include_xml && options.format != "json" {
        return Err("--include-xml requires --format json".into());
    }
    if options.changes_only || options.fail_on_diff || options.ocr_only {
        return Err(
            "Use --changes-only/--fail-on-diff with compare and --ocr-only with extract-images"
                .into(),
        );
    }
    let selected_page_numbers = options
        .pages
        .clone()
        .or_else(|| {
            bundle
                .page_selection
                .as_ref()
                .map(|selection| selection.selected_page_numbers.clone())
        })
        .unwrap_or_else(|| bundle.pages.iter().map(|page| page.page_number).collect());
    let available_pages = bundle
        .pages
        .iter()
        .map(|page| page.page_number)
        .collect::<BTreeSet<_>>();
    let missing_page_records = selected_page_numbers
        .iter()
        .filter(|page| !available_pages.contains(page))
        .copied()
        .collect::<Vec<_>>();
    bundle
        .pages
        .retain(|page| selected_page_numbers.contains(&page.page_number));
    if options.pages.is_some() {
        bundle.page_selection = Some(scrupulous_switcher::pdf_debug::PdfDebugPageSelection {
            source_page_count,
            selected_page_numbers: selected_page_numbers.clone(),
        });
    }

    let summary = scrupulous_switcher::pdf_debug::summary_json(&bundle)?;
    let pages = bundle
        .pages
        .iter()
        .map(|page| pdf_debug_page_value(page, &options.stages, options.include_images))
        .collect::<Result<Vec<_>, _>>()?;
    let selection_source = if options.pages.is_some() {
        "cli"
    } else if bundle.page_selection.is_some() {
        "bundle"
    } else {
        "all_available"
    };
    let mut report = serde_json::json!({
        "kind": "pdf_import_debug_analysis",
        "source_filename": bundle.source_pdf.filename,
        "source_pdf_bytes": bundle.source_pdf.size_bytes,
        "source_page_count": source_page_count,
        "import_completed": bundle.import_completed,
        "import_error": bundle.import_error,
        "page_selection": {
            "requested_pages": selected_page_numbers,
            "selection_source": selection_source,
            "available_page_records": available_pages,
            "missing_page_records": missing_page_records,
        },
        "title_page": bundle.title_page,
        "pdf_extraction": bundle.pdf_extraction,
        "pdf_document_info": bundle.pdf_document_info,
        "summary": summary,
        "pages": pages,
        "corrections": bundle.corrections,
        "change_log": bundle.change_log,
    });
    if options.include_xml {
        report["screenplay_xml"] = serde_json::Value::String(bundle.screenplay.xml);
    }
    let output = render_pdf_analysis(&report, &options.format)?;
    write_pdf_debug_output(&[input], &options.output, &output)
}

fn pdf_import_debugging_extract_images(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = Path::new(arg(args, 0)?);
    let output_dir = Path::new(arg(args, 1)?);
    let bytes = bounded_read(
        input,
        scrupulous_switcher::pdf_debug::MAX_PDF_DEBUG_BUNDLE_BYTES,
    )?;
    let bundle = scrupulous_switcher::pdf_debug::read_bundle(&bytes)?;
    let source_page_count = pdf_debug_source_page_count(&bundle);
    let options = parse_pdf_debug_command_options(&args[2..], source_page_count)?;
    if options.include_images || options.include_xml || options.changes_only || options.fail_on_diff
    {
        return Err("Use only page-selection flags and --ocr-only with extract-images".into());
    }
    std::fs::create_dir_all(output_dir)?;
    let selected_page_numbers = options
        .pages
        .or_else(|| {
            bundle
                .page_selection
                .as_ref()
                .map(|selection| selection.selected_page_numbers.clone())
        })
        .unwrap_or_else(|| bundle.pages.iter().map(|page| page.page_number).collect());
    let mut files = Vec::new();
    let mut missing_pages = Vec::new();
    let mut errors = Vec::new();
    for page_number in &selected_page_numbers {
        let Some(page) = bundle
            .pages
            .iter()
            .find(|page| page.page_number == *page_number)
        else {
            missing_pages.push(*page_number);
            continue;
        };
        let mut images = Vec::new();
        if !options.ocr_only {
            images.push(("source", page.source_image.as_ref()));
        }
        images.push(("ocr", page.ocr_image.as_ref()));
        for (label, image) in images {
            let Some(image) = image else {
                continue;
            };
            match scrupulous_switcher::pdf_debug::decode_page_image(image) {
                Ok(png) => {
                    let name = format!("page-{page_number:04}-{label}.png");
                    let path = output_dir.join(&name);
                    scrupulous_studio_engine::io::atomic_write(&path, &png)?;
                    files.push(path.display().to_string());
                }
                Err(error) => errors.push(format!("page {page_number} {label} image: {error}")),
            }
        }
    }
    let manifest = serde_json::json!({
        "kind": "pdf_import_debug_images",
        "source_filename": bundle.source_pdf.filename,
        "output_directory": output_dir.display().to_string(),
        "selected_pages": selected_page_numbers,
        "extracted_files": files,
        "missing_page_records": missing_pages,
        "errors": errors,
    });
    let rendered = if options.format == "json" {
        let mut output = serde_json::to_vec_pretty(&manifest)?;
        output.push(b'\n');
        output
    } else {
        let mut output = String::new();
        heading(
            &mut output,
            1,
            "Extracted PDF Debug Images",
            options.format == "markdown",
        );
        for path in manifest["extracted_files"].as_array().into_iter().flatten() {
            output.push_str(&format!("- {}\n", path.as_str().unwrap_or("")));
        }
        for page in manifest["missing_page_records"]
            .as_array()
            .into_iter()
            .flatten()
        {
            output.push_str(&format!("Missing page record: {page}\n"));
        }
        for error in manifest["errors"].as_array().into_iter().flatten() {
            output.push_str(&format!("Image error: {error}\n"));
        }
        output.into_bytes()
    };
    write_pdf_debug_output(&[input], &options.output, &rendered)?;
    if files.is_empty() {
        return Err("No page images were extracted from the selected bundle pages".into());
    }
    Ok(())
}

fn pdf_debug_page_value(
    page: &scrupulous_switcher::pdf_debug::PdfDebugPageRecord,
    stages: &BTreeSet<String>,
    include_images: bool,
) -> Result<serde_json::Value, serde_json::Error> {
    let mut value = serde_json::to_value(page)?;
    let Some(object) = value.as_object_mut() else {
        return Ok(value);
    };
    let stage_keys = [
        ("pdf-text", "pdf_text_layer_lines"),
        ("ocr", "ocr_recognized_lines"),
        ("ocr", "scan_recognition"),
        ("ocr", "orientation_attempts"),
        ("ocr", "ocr_image"),
        ("extracted", "extracted_lines"),
        ("layout", "layout_ready_lines"),
        ("elements", "body_page_status"),
        ("elements", "imported_elements"),
        ("elements", "screenplay_body_start_page"),
        ("observations", "recognition_observations"),
        ("observations", "stage_history"),
        ("observations", "page_finished"),
        ("observations", "capture_errors"),
        ("observations", "removed_margin_punch_holes"),
    ];
    for (stage, key) in stage_keys {
        if !stages.contains(stage) {
            object.remove(key);
        }
    }
    for key in ["source_image", "ocr_image", "image"] {
        if let Some(image) = object
            .get_mut(key)
            .and_then(serde_json::Value::as_object_mut)
        {
            image.insert(
                "payload_included".into(),
                serde_json::Value::Bool(include_images),
            );
            if !include_images {
                image.remove("data_base64");
            }
        }
    }
    Ok(value)
}

fn render_pdf_analysis(
    report: &serde_json::Value,
    format: &str,
) -> Result<Vec<u8>, serde_json::Error> {
    if format == "json" {
        let mut output = serde_json::to_vec_pretty(report)?;
        output.push(b'\n');
        return Ok(output);
    }
    let markdown = format == "markdown";
    let mut output = String::new();
    let source = report["source_filename"]
        .as_str()
        .unwrap_or("PDF debug bundle");
    heading(
        &mut output,
        1,
        &format!("PDF Import Analysis: {source}"),
        markdown,
    );
    output.push_str(&format!(
        "Import completed: {} | Source pages: {} | Captured page records: {}\n\n",
        report["import_completed"],
        report["source_page_count"],
        report["pages"].as_array().map_or(0, Vec::len)
    ));
    if let Some(summary) = report["summary"]["summary"].as_object() {
        heading(&mut output, 2, "Import Totals", markdown);
        for key in [
            "body_pages_with_imported_elements",
            "imported_element_count",
            "pages_with_selectable_pdf_text",
            "selectable_pdf_text_lines",
            "pages_with_ocr_text",
            "ocr_recognized_lines",
            "final_extracted_lines",
            "pdf_extraction_status",
        ] {
            if let Some(value) = summary.get(key) {
                output.push_str(&format!("- **{key}:** {value}\n"));
            }
        }
        output.push('\n');
    }
    if let Some(error) = report["import_error"].as_str() {
        output.push_str(&format!("Import error: {error}\n\n"));
    }
    if let Some(title_page) = report["title_page"].as_object() {
        heading(&mut output, 2, "Title Page", markdown);
        for key in [
            "title",
            "credit",
            "author",
            "source",
            "draft_date",
            "contact",
        ] {
            if let Some(value) = title_page.get(key).and_then(serde_json::Value::as_str)
                && !value.is_empty()
            {
                output.push_str(&format!("- **{key}:** {value}\n"));
            }
        }
        output.push('\n');
    }
    if let Some(summary) = report["summary"]["summary"].as_object() {
        if let Some(signals) = summary
            .get("diagnostic_signals")
            .and_then(serde_json::Value::as_array)
        {
            heading(&mut output, 2, "Diagnostic Signals", markdown);
            if signals.is_empty() {
                output.push_str("No diagnostic signals were emitted.\n\n");
            }
            for signal in signals {
                let code = signal["code"].as_str().unwrap_or("signal");
                output.push_str(&format!("- **{code}:** {}\n", signal["evidence"]));
                if let Some(suggestion) = signal["suggestion"].as_str() {
                    output.push_str(&format!("  - Suggested inspection: {suggestion}\n"));
                }
            }
            output.push('\n');
        }
    }
    if let Some(info) = report["pdf_document_info"].as_object() {
        heading(&mut output, 2, "PDF Document Info", markdown);
        for (key, value) in info {
            output.push_str(&format!("- **{key}:** {value}\n"));
        }
        output.push('\n');
    }
    if let Some(missing) = report["page_selection"]["missing_page_records"]
        .as_array()
        .filter(|missing| !missing.is_empty())
    {
        heading(&mut output, 2, "Missing Page Evidence", markdown);
        output.push_str(&format!(
            "No page records were present for: {}\n\n",
            missing
                .iter()
                .map(|page| page.as_u64().unwrap_or_default().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for (key, label) in [
        ("corrections", "User Corrections"),
        ("change_log", "Correction Change Log"),
    ] {
        if let Some(entries) = report[key].as_array().filter(|entries| !entries.is_empty()) {
            heading(&mut output, 2, label, markdown);
            output.push_str(&serde_json::to_string_pretty(entries)?);
            output.push_str("\n\n");
        }
    }
    if let Some(pages) = report["pages"].as_array() {
        for page in pages {
            let page_number = page["page_number"].as_u64().unwrap_or_default();
            heading(&mut output, 2, &format!("Page {page_number}"), markdown);
            output.push_str(&format!(
                "Status: {} | Finished: {} | Dimensions: {:.1} × {:.1} pt\n\n",
                page["body_page_status"],
                page["page_finished"],
                page["page_width_points"].as_f64().unwrap_or_default(),
                page["page_height_points"].as_f64().unwrap_or_default()
            ));
            output.push_str(&format!(
                "Rotation: declared={:?}, OCR={}; OCR raster={} × {} px; margin punch holes removed={}\n\n",
                page["declared_rotation_degrees"],
                page["ocr_rotation_degrees"],
                page["ocr_image_width_px"],
                page["ocr_image_height_px"],
                page["removed_margin_punch_holes"]
            ));
            for (key, label) in [
                ("source_image", "Source raster"),
                ("ocr_image", "OCR raster"),
            ] {
                if !page[key].is_null() {
                    output.push_str(&format!(
                        "{label}: path={:?}, stage={}, dimensions={} × {} px, payload included={}\n",
                        page[key]["path"],
                        page[key]["stage"],
                        page[key]["width_px"],
                        page[key]["height_px"],
                        page[key]["payload_included"]
                    ));
                }
            }
            if !page["scan_recognition"].is_null() {
                output.push_str(&format!(
                    "Scan recognition: {}\n",
                    serde_json::to_string(&page["scan_recognition"])?
                ));
            }
            if let Some(attempts) = page["orientation_attempts"].as_array() {
                output.push_str(&format!(
                    "Orientation attempts: {}\n",
                    serde_json::to_string(attempts)?
                ));
            }
            output.push('\n');
            for (key, label) in [
                ("pdf_text_layer_lines", "PDF text layer"),
                ("ocr_recognized_lines", "OCR recognized text"),
                ("extracted_lines", "Merged page text"),
                ("layout_ready_lines", "Layout-ready text"),
                ("imported_elements", "Imported screenplay elements"),
            ] {
                append_pdf_debug_lines(&mut output, label, &page[key], markdown);
            }
            append_pdf_debug_observations(&mut output, &page["recognition_observations"], markdown);
            if let Some(stages) = page["stage_history"].as_array() {
                output.push_str(&format!(
                    "Stage history: {}\n\n",
                    stages
                        .iter()
                        .map(|stage| stage.as_str().unwrap_or(""))
                        .collect::<Vec<_>>()
                        .join(" → ")
                ));
            }
            if let Some(errors) = page["capture_errors"].as_array() {
                for error in errors {
                    output.push_str(&format!("Capture error: {error}\n"));
                }
            }
        }
    }
    if report["screenplay_xml"].as_str().is_some() {
        output.push_str("Full screenplay XML is included in the JSON report.\n");
    }
    Ok(output.into_bytes())
}

fn heading(output: &mut String, level: usize, text: &str, markdown: bool) {
    if markdown {
        output.push_str(&format!("{} {text}\n\n", "#".repeat(level)));
    } else {
        output.push_str(&format!("{text}\n{}\n", "=".repeat(text.len().min(80))));
    }
}

fn append_pdf_debug_lines(
    output: &mut String,
    label: &str,
    lines: &serde_json::Value,
    markdown: bool,
) {
    let Some(lines) = lines.as_array().filter(|lines| !lines.is_empty()) else {
        return;
    };
    output.push_str(&format!("**{label} ({} lines)**\n", lines.len()));
    for line in lines {
        let text = line["text"].as_str().unwrap_or("");
        let coordinates = line["x"]
            .as_f64()
            .zip(line["y"].as_f64())
            .map(|(x, y)| format!("({x:.1}, {y:.1}) "))
            .unwrap_or_default();
        let kind = line["kind"].as_str().unwrap_or("");
        if kind.is_empty() {
            output.push_str(&format!("- {coordinates}{text}\n"));
        } else {
            output.push_str(&format!("- {coordinates}[{kind}] {text}\n"));
        }
    }
    if markdown {
        output.push('\n');
    } else {
        output.push('\n');
    }
}

fn append_pdf_debug_observations(
    output: &mut String,
    observations: &serde_json::Value,
    markdown: bool,
) {
    let Some(observations) = observations.as_array().filter(|items| !items.is_empty()) else {
        return;
    };
    heading(output, 3, "Recognition Observations", markdown);
    for observation in observations {
        output.push_str(&format!(
            "- {:?}, region {:?}, pass {}/{} (final: {})\n",
            observation["stage"],
            observation["region"],
            observation["completed"],
            observation["total"],
            observation["final_text"]
        ));
        append_pdf_debug_lines(output, "Snapshot", &observation["lines"], markdown);
    }
    output.push('\n');
}

fn pdf_import_debugging_compare(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let before_path = Path::new(arg(args, 0)?);
    let after_path = Path::new(arg(args, 1)?);
    let before_bytes = bounded_read(
        before_path,
        scrupulous_switcher::pdf_debug::MAX_PDF_DEBUG_BUNDLE_BYTES,
    )?;
    let after_bytes = bounded_read(
        after_path,
        scrupulous_switcher::pdf_debug::MAX_PDF_DEBUG_BUNDLE_BYTES,
    )?;
    let before = scrupulous_switcher::pdf_debug::read_bundle(&before_bytes)?;
    let after = scrupulous_switcher::pdf_debug::read_bundle(&after_bytes)?;
    let source_page_count =
        pdf_debug_source_page_count(&before).max(pdf_debug_source_page_count(&after));
    let options = parse_pdf_debug_command_options(&args[2..], source_page_count)?;
    if options.include_images || options.include_xml || options.ocr_only {
        return Err(
            "--include-images/--include-xml apply to analyze and --ocr-only to extract-images"
                .into(),
        );
    }
    let page_numbers = options.pages.clone().unwrap_or_else(|| {
        before
            .pages
            .iter()
            .chain(&after.pages)
            .map(|page| page.page_number)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    });
    let stages = PDF_DEBUG_STAGES
        .iter()
        .filter(|stage| options.stages.contains(**stage))
        .map(|stage| (*stage).to_owned())
        .collect::<Vec<_>>();
    let title_page_changed =
        serde_json::to_value(&before.title_page)? != serde_json::to_value(&after.title_page)?;
    let pdf_document_info_changed = serde_json::to_value(&before.pdf_document_info)?
        != serde_json::to_value(&after.pdf_document_info)?;
    let mut compared_pages = Vec::new();
    let mut changed_page_count = 0usize;
    let mut changed_stage_count = 0usize;
    for page_number in &page_numbers {
        let before_page = before
            .pages
            .iter()
            .find(|page| page.page_number == *page_number);
        let after_page = after
            .pages
            .iter()
            .find(|page| page.page_number == *page_number);
        let mut stage_diffs = Vec::new();
        for stage in &stages {
            let left = pdf_debug_stage_lines(before_page, stage);
            let right = pdf_debug_stage_lines(after_page, stage);
            let changes = sequence_diff(&left, &right);
            let identical = changes.is_empty();
            if !identical {
                changed_stage_count += 1;
            }
            if options.changes_only && identical {
                continue;
            }
            stage_diffs.push(serde_json::json!({
                "stage": stage,
                "baseline_line_count": left.len(),
                "candidate_line_count": right.len(),
                "identical": identical,
                "changes": changes,
            }));
        }
        let changed = before_page.is_none()
            || after_page.is_none()
            || !stage_diffs.iter().all(|stage| stage["identical"] == true);
        if changed {
            changed_page_count += 1;
        }
        if options.changes_only && !changed {
            continue;
        }
        compared_pages.push(serde_json::json!({
            "page_number": page_number,
            "baseline_present": before_page.is_some(),
            "candidate_present": after_page.is_some(),
            "stage_diffs": stage_diffs,
        }));
    }
    let import_status_changed = before.import_completed != after.import_completed;
    let differences_detected = changed_page_count > 0
        || title_page_changed
        || pdf_document_info_changed
        || import_status_changed;
    let report = serde_json::json!({
        "kind": "pdf_import_debug_comparison",
        "baseline_filename": before.source_pdf.filename,
        "candidate_filename": after.source_pdf.filename,
        "baseline_import_completed": before.import_completed,
        "candidate_import_completed": after.import_completed,
        "import_status_changed": import_status_changed,
        "baseline_title_page": before.title_page,
        "candidate_title_page": after.title_page,
        "title_page_changed": title_page_changed,
        "baseline_pdf_document_info": before.pdf_document_info,
        "candidate_pdf_document_info": after.pdf_document_info,
        "pdf_document_info_changed": pdf_document_info_changed,
        "source_page_count": source_page_count,
        "selected_pages": page_numbers,
        "changed_page_count": changed_page_count,
        "changed_stage_count": changed_stage_count,
        "differences_detected": differences_detected,
        "changes_only": options.changes_only,
        "pages": compared_pages,
    });
    let output = render_pdf_comparison(&report, &options.format)?;
    write_pdf_debug_output(&[before_path, after_path], &options.output, &output)?;
    if options.fail_on_diff && differences_detected {
        return Err(format!(
            "PDF import comparison found {} changed page(s) and {} changed stage(s)",
            changed_page_count, changed_stage_count
        )
        .into());
    }
    Ok(())
}

fn pdf_debug_stage_lines(
    page: Option<&scrupulous_switcher::pdf_debug::PdfDebugPageRecord>,
    stage: &str,
) -> Vec<String> {
    let Some(page) = page else {
        return Vec::new();
    };
    let lines = match stage {
        "pdf-text" => page
            .pdf_text_layer_lines
            .iter()
            .map(debug_line_signature)
            .collect(),
        "ocr" => page
            .ocr_recognized_lines
            .iter()
            .map(debug_line_signature)
            .collect(),
        "extracted" => page
            .extracted_lines
            .iter()
            .map(debug_line_signature)
            .collect(),
        "layout" => page
            .layout_ready_lines
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(debug_line_signature)
            .collect(),
        "elements" => page
            .imported_elements
            .iter()
            .map(|element| {
                format!(
                    "{} | scene={:?} omitted={} dual={} continued={} | {}",
                    element.kind,
                    element.scene_number,
                    element.omitted,
                    element.dual,
                    element.continued_from_previous_page,
                    element.text
                )
            })
            .collect(),
        "observations" => page
            .recognition_observations
            .iter()
            .flat_map(|observation| {
                observation.lines.iter().map(move |line| {
                    format!(
                        "{:?} region={:?} pass={}/{} final={} | {}",
                        observation.stage,
                        observation.region,
                        observation.completed,
                        observation.total,
                        observation.final_text,
                        debug_line_signature(line)
                    )
                })
            })
            .collect(),
        _ => Vec::new(),
    };
    lines
}

fn debug_line_signature(line: &scrupulous_switcher::pdf_debug::PdfDebugEvidenceLine) -> String {
    format!("x={:.1} y={:.1} {}", line.x, line.y, line.text)
}

fn sequence_diff(before: &[String], after: &[String]) -> Vec<serde_json::Value> {
    sequence_alignment(before, after)
        .0
        .into_iter()
        .filter_map(|edit| match edit {
            SequenceEdit::Match(..) => None,
            SequenceEdit::Remove(index) => {
                Some(serde_json::json!({"change": "removed", "text": before[index]}))
            }
            SequenceEdit::Add(index) => {
                Some(serde_json::json!({"change": "added", "text": after[index]}))
            }
        })
        .collect()
}

enum SequenceEdit {
    Match(usize, usize),
    Remove(usize),
    Add(usize),
}

/// Returns ordered edits and whether only the common ends could be aligned within the LCS budget.
fn sequence_alignment<T: Eq>(before: &[T], after: &[T]) -> (Vec<SequenceEdit>, bool) {
    use SequenceEdit::*;
    const MAX_LCS_CELLS: usize = 4_000_000;
    let cells = before
        .len()
        .saturating_add(1)
        .saturating_mul(after.len().saturating_add(1));
    if cells > MAX_LCS_CELLS {
        let mut prefix = 0;
        while prefix < before.len().min(after.len()) && before[prefix] == after[prefix] {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < before.len().saturating_sub(prefix)
            && suffix < after.len().saturating_sub(prefix)
            && before[before.len() - 1 - suffix] == after[after.len() - 1 - suffix]
        {
            suffix += 1;
        }
        let changes = (0..prefix)
            .map(|index| Match(index, index))
            .chain((prefix..before.len() - suffix).map(Remove))
            .chain((prefix..after.len() - suffix).map(Add))
            .chain((0..suffix).map(|offset| {
                Match(
                    before.len() - suffix + offset,
                    after.len() - suffix + offset,
                )
            }))
            .collect();
        return (changes, prefix + suffix < before.len().min(after.len()));
    }
    let mut lcs = vec![vec![0usize; after.len() + 1]; before.len() + 1];
    for i in (0..before.len()).rev() {
        for j in (0..after.len()).rev() {
            lcs[i][j] = if before[i] == after[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut changes = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < before.len() || j < after.len() {
        if i < before.len() && j < after.len() && before[i] == after[j] {
            changes.push(Match(i, j));
            i += 1;
            j += 1;
        } else if i < before.len() && (j == after.len() || lcs[i + 1][j] >= lcs[i][j + 1]) {
            changes.push(Remove(i));
            i += 1;
        } else if j < after.len() {
            changes.push(Add(j));
            j += 1;
        }
    }
    (changes, false)
}

fn render_pdf_comparison(
    report: &serde_json::Value,
    format: &str,
) -> Result<Vec<u8>, serde_json::Error> {
    if format == "json" {
        let mut output = serde_json::to_vec_pretty(report)?;
        output.push(b'\n');
        return Ok(output);
    }
    let markdown = format == "markdown";
    let mut output = String::new();
    heading(
        &mut output,
        1,
        &format!(
            "PDF Import Comparison: {} → {}",
            report["baseline_filename"].as_str().unwrap_or("baseline"),
            report["candidate_filename"].as_str().unwrap_or("candidate")
        ),
        markdown,
    );
    output.push_str(&format!(
        "Changed pages: {} | Changed stages: {} | Selected pages: {:?}\n\n",
        report["changed_page_count"], report["changed_stage_count"], report["selected_pages"]
    ));
    if report["import_status_changed"] == true {
        output.push_str(&format!(
            "Import completion changed: baseline={}, candidate={}\n\n",
            report["baseline_import_completed"], report["candidate_import_completed"]
        ));
    }
    if report["baseline_title_page"] != report["candidate_title_page"] {
        heading(&mut output, 2, "Title Page Changes", markdown);
        output.push_str(&format!(
            "Before: {}\nAfter: {}\n\n",
            report["baseline_title_page"], report["candidate_title_page"]
        ));
    }
    if report["pdf_document_info_changed"] == true {
        heading(&mut output, 2, "PDF Metadata Changes", markdown);
        output.push_str(&format!(
            "Before: {}\nAfter: {}\n\n",
            report["baseline_pdf_document_info"], report["candidate_pdf_document_info"]
        ));
    }
    if let Some(pages) = report["pages"].as_array() {
        for page in pages {
            heading(
                &mut output,
                2,
                &format!("Page {}", page["page_number"]),
                markdown,
            );
            for stage in page["stage_diffs"].as_array().into_iter().flatten() {
                let label = stage["stage"].as_str().unwrap_or("stage");
                output.push_str(&format!(
                    "### {label}: {} → {} lines\n",
                    stage["baseline_line_count"], stage["candidate_line_count"]
                ));
                if stage["identical"] == true {
                    output.push_str("No changes.\n\n");
                } else if let Some(changes) = stage["changes"].as_array() {
                    for change in changes {
                        let prefix = if change["change"] == "added" {
                            "+"
                        } else {
                            "-"
                        };
                        output.push_str(&format!("{prefix} {}\n", change["text"]));
                    }
                    output.push('\n');
                }
            }
            if page["baseline_present"] != true || page["candidate_present"] != true {
                output.push_str(&format!(
                    "Page record availability: baseline={}, candidate={}\n\n",
                    page["baseline_present"], page["candidate_present"]
                ));
            }
        }
    }
    Ok(output.into_bytes())
}

fn print_json(value: &impl serde::Serialize) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    out.write_all(b"\n")?;
    Ok(())
}

#[derive(Default)]
struct ConvertOptions {
    input: Option<String>,
    output: Option<String>,
    from_format: Option<String>,
    to_format: Option<String>,
    recalculate_fdx_scenes: bool,
}

fn format_token(value: &str) -> String {
    value
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .replace([' ', '_'], "-")
}

fn input_extension(format: &str) -> Result<&'static str, String> {
    // `--from` supplies a suffix hint to the normal opener. Aliases for Avid, formatted
    // text, and plain text all enter TXT detection, so content still decides the parser.
    match format_token(format).as_str() {
        "scrupulous" | "json" => Ok("scrupulous"),
        "fdx"
        | "finaldraft"
        | "final-draft"
        | "fdx11"
        | "fdx-11"
        | "finaldraft11"
        | "final-draft-11"
        | "fdx12"
        | "fdx-12"
        | "finaldraft12"
        | "finaldraft-12"
        | "final-draft-12"
        | "fdx12-native"
        | "fdx-12-native"
        | "final-draft-12-native"
        | "fdx13"
        | "fdx-13"
        | "finaldraft13"
        | "finaldraft-13"
        | "final-draft-13"
        | "fdx-native"
        | "final-draft-native"
        | "fdx13-native"
        | "fdx-13-native"
        | "final-draft-13-native" => Ok("fdx"),
        "fdr" => Ok("fdr"),
        "fadein" | "fade-in" => Ok("fadein"),
        "fountain" => Ok("fountain"),
        "scruple" | "scrupule" => Ok("scrupule"),
        "srt" | "subrip" | "sub-rip" => Ok("srt"),
        "vtt" | "webvtt" | "web-vtt" => Ok("vtt"),
        "ass" | "advanced-substation-alpha" => Ok("ass"),
        "ssa" | "substation-alpha" => Ok("ssa"),
        "txt" | "text" | "formatted-text" | "plain-text" | "unformatted-text" => Ok("txt"),
        "md" | "markdown" => Ok("markdown"),
        "pdf" => Ok("pdf"),
        "html" | "htm" | "xhtml" => Ok("html"),
        "dita" | "ditamap" | "dita-topic" | "dita-map" => Ok("dita"),
        "rtf" | "richtext" | "rich-text" => Ok("rtf"),
        "docx" | "word" => Ok("docx"),
        "abw" | "abiword" => Ok("abw"),
        "odt" | "opendocument" | "open-document-text" => Ok("odt"),
        "xml" | "osf" | "openscreenplay" | "open-screenplay" | "schedule" | "schedule-xml"
        | "scheduling" | "openscheduling" | "open-scheduling" => Ok("xml"),
        "avid" | "avid-script" | "avid-script-based-editing" => Ok("txt"),
        "sbx" | "studiobinder" | "studio-binder" => Ok("sbx"),
        "astx" | "adobe-story" => Ok("astx"),
        "celtx" => Ok("celtx"),
        "cxscript" => Ok("cxscript"),
        "fb2" | "fictionbook" => Ok("fb2"),
        "highland" => Ok("highland"),
        "wdz" | "writerduet" | "writer-duet" => Ok("wdz"),
        "trelby" => Ok("trelby"),
        "scriv" | "scrivener" => Ok("scriv"),
        _ => Err(format!("Unsupported input format '{format}'")),
    }
}

fn output_format(format: &str) -> Result<scrupulous_switcher::ExportFormat, String> {
    // Keep the requested encoder even for shared suffixes. For example, `--to schedule`
    // writes scheduling XML and `--to xml` writes Open Screenplay Format.
    use scrupulous_switcher::ExportFormat as F;
    match format_token(format).as_str() {
        "avid" | "avid-script" | "avid-script-based-editing" => Ok(F::AvidScript),
        "astx" | "adobe-story" => Ok(F::AdobeStory),
        "celtx" | "cxscript" => Ok(F::Celtx),
        "epub" | "ebook" => Ok(F::Ebook),
        "fb2" | "fictionbook" => Ok(F::Fb2),
        "fadein" | "fade-in" => Ok(F::FadeIn),
        "fdx" | "fdr" | "finaldraft" | "final-draft" => Ok(F::FinalDraft),
        "fdx11" | "fdx-11" | "finaldraft11" | "final-draft-11" => Ok(F::FinalDraft11),
        "fdx12" | "fdx-12" | "fdx12-13" | "fdx-12-13" | "finaldraft12" | "finaldraft-12"
        | "finaldraft12-13" | "finaldraft-12-13" | "final-draft-12" | "final-draft-12-13" => {
            Ok(F::FinalDraft12)
        }
        "fdx13" | "fdx-13" | "finaldraft13" | "finaldraft-13" | "final-draft-13" => {
            Ok(F::FinalDraft13)
        }
        "fdx-native" | "final-draft-native" => Ok(F::FinalDraftNative),
        "fdx13-native" | "fdx-13-native" | "final-draft-13-native" => Ok(F::FinalDraft13Native),
        "fdx12-native" | "fdx-12-native" | "final-draft-12-native" => Ok(F::FinalDraft12Native),
        "formatted-text" | "formatted-txt" | "txt" | "text" => Ok(F::FormattedText),
        "fountain" => Ok(F::Fountain),
        "scruple" | "scrupule" => Ok(F::Scruple),
        "simplified-fountain" => Ok(F::SimplifiedFountain),
        "html" | "htm" => Ok(F::Html),
        "dita" | "dita-topic" => Ok(F::Dita),
        "tex" | "latex" => Ok(F::Latex),
        "typ" | "typst" => Ok(F::Typst),
        "adoc" | "asciidoc" => Ok(F::AsciiDoc),
        "md" | "markdown" => Ok(F::Markdown),
        "docx" | "word" => Ok(F::Docx),
        "abw" | "abiword" => Ok(F::AbiWord),
        "highland" => Ok(F::Highland),
        "wdz" | "writerduet" | "writer-duet" => Ok(F::WriterDuet),
        "schedule" | "scheduling" | "openscheduling" | "open-scheduling" | "schedule-xml" => {
            Ok(F::OpenScheduling)
        }
        "sbx" | "studiobinder" | "studio-binder" => Ok(F::StudioBinder),
        "rtf" | "richtext" | "rich-text" => Ok(F::RichText),
        "scriv" | "scrivener" => Ok(F::Scrivener),
        "trelby" => Ok(F::Trelby),
        "plain-text" | "unformatted-text" | "unformatted-txt" => Ok(F::UnformattedText),
        "xml" | "osf" | "openscreenplay" | "open-screenplay" => Ok(F::OpenScreenplay),
        "odt" | "opendocument" | "open-document-text" => Ok(F::OpenDocumentText),
        "pdf" => Ok(F::Pdf),
        "srt" | "subrip" | "sub-rip" => Ok(F::SubRip),
        "vtt" | "webvtt" | "web-vtt" => Ok(F::WebVtt),
        "ass" | "advanced-substation-alpha" => Ok(F::AdvancedSubStationAlpha),
        "ssa" | "substation-alpha" => Ok(F::SubStationAlpha),
        "zip-webp" | "webp-zip" | "page-images-webp" => Ok(F::ZipWebp),
        "zip-png" | "png-zip" | "page-images-png" => Ok(F::ZipPng),
        "zip-jpeg" | "zip-jpg" | "jpeg-zip" | "jpg-zip" | "page-images-jpeg" => Ok(F::ZipJpeg),
        "zip-svg" | "svg-zip" | "page-images-svg" => Ok(F::ZipSvg),
        "scrupulous" | "json" => Ok(F::ScrupulousStudio),
        _ => Err(format!("Unsupported output format '{format}'")),
    }
}

fn parse_convert_options(args: &[String]) -> Result<ConvertOptions, String> {
    let mut options = ConvertOptions::default();
    let mut positional = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--recalculate-fdx-scenes" {
            options.recalculate_fdx_scenes = true;
            i += 1;
            continue;
        }
        if arg == "-i"
            || arg == "--input"
            || arg == "-o"
            || arg == "--output"
            || arg == "--from"
            || arg == "--to"
        {
            let value = args
                .get(i + 1)
                .ok_or_else(|| format!("Missing value after {arg}"))?
                .clone();
            match arg {
                "-i" | "--input" => {
                    if options.input.replace(value).is_some() {
                        return Err("Input was specified more than once".into());
                    }
                }
                "-o" | "--output" => {
                    if options.output.replace(value).is_some() {
                        return Err("Output was specified more than once".into());
                    }
                }
                "--from" => {
                    if options.from_format.replace(value).is_some() {
                        return Err("--from was specified more than once".into());
                    }
                }
                "--to" => {
                    if options.to_format.replace(value).is_some() {
                        return Err("--to was specified more than once".into());
                    }
                }
                _ => unreachable!(),
            }
            i += 2;
            continue;
        }
        if let Some(value) = arg.strip_prefix("--from=") {
            if options.from_format.replace(value.to_owned()).is_some() {
                return Err("--from was specified more than once".into());
            }
        } else if let Some(value) = arg.strip_prefix("--to=") {
            if options.to_format.replace(value.to_owned()).is_some() {
                return Err("--to was specified more than once".into());
            }
        } else if let Some(value) = arg.strip_prefix("-i=") {
            if options.input.replace(value.to_owned()).is_some() {
                return Err("Input was specified more than once".into());
            }
        } else if let Some(value) = arg.strip_prefix("-o=") {
            if options.output.replace(value.to_owned()).is_some() {
                return Err("Output was specified more than once".into());
            }
        } else if arg.starts_with('-') && arg != "-" {
            return Err(format!("Unknown convert option '{arg}'"));
        } else {
            positional.push(args[i].clone());
        }
        i += 1;
    }

    if options.input.is_none() && !positional.is_empty() {
        options.input = Some(positional.remove(0));
    }
    if options.output.is_none() && !positional.is_empty() {
        options.output = Some(positional.remove(0));
    }
    if !positional.is_empty() {
        return Err("Too many positional arguments for convert".into());
    }
    if options.input.is_none() || options.output.is_none() {
        return Err(format!("Missing convert input or output.\n{HELP}"));
    }
    if options.output.as_deref() == Some("-") && options.to_format.is_none() {
        return Err("Converting to stdout requires --to FORMAT".into());
    }
    Ok(options)
}

fn bounded_read(path: &Path, max_bytes: usize) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    bounded_read_from(std::fs::File::open(path)?, max_bytes)
}

fn bounded_read_from(
    reader: impl Read,
    max_bytes: usize,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    reader.take(max_bytes as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(format!("Input exceeds {} MiB limit", max_bytes / (1024 * 1024)).into());
    }
    Ok(bytes)
}

#[derive(serde::Serialize)]
struct ImportFileDiagnostic {
    path: String,
    detected_format: String,
    imported: bool,
    screenplay_like: bool,
    source_bytes: Option<u64>,
    input_limit_bytes: u64,
    source_pages: Option<usize>,
    pdf_extraction: Option<PdfExtractionDiagnostic>,
    title: Option<String>,
    title_page_metadata: Option<ImportTitlePageMetadata>,
    scenes: usize,
    omitted_scenes: usize,
    characters: usize,
    paragraphs: usize,
    words: usize,
    element_counts: BTreeMap<String, usize>,
    diagnosis: Option<ImportDiagnosis>,
    conversion_limits: Vec<String>,
    fdx_issues: Vec<scrupulous_switcher::fdx::FdxIssue>,
    quality_warnings: Vec<String>,
    error: Option<String>,
}

#[derive(serde::Serialize)]
struct ImportDiagnosis {
    likely_issue: String,
    evidence: Vec<String>,
    suggested_files: Vec<String>,
}

#[derive(serde::Serialize)]
struct PdfExtractionDiagnostic {
    status: String,
    encryption: Option<String>,
    creator: Option<String>,
    creator_tool: Option<String>,
    producer: Option<String>,
    detected_application: Option<String>,
    recommended_method_order: Vec<String>,
    source_detection_evidence: Vec<String>,
    pages_with_content_streams: usize,
    pages_with_text_operators: usize,
    pages_with_decoded_text: usize,
    pages_with_image_xobjects: usize,
    decoded_text_characters: usize,
    non_whitespace_characters: usize,
    alphanumeric_characters: usize,
    alphanumeric_ratio: Option<f64>,
    replacement_characters: usize,
    content_stream_filters: BTreeMap<String, usize>,
}

#[derive(serde::Serialize)]
struct ImportTitlePageMetadata {
    credit: String,
    author: String,
    source: String,
    draft_date: String,
    contact: String,
}

#[derive(serde::Serialize)]
struct ImportBatchSummary {
    files: usize,
    imported: usize,
    failed: usize,
    screenplay_like: usize,
    imported_not_screenplay_like: usize,
    files_over_input_limit: usize,
    pdf_files_analyzed: usize,
    pdf_pages_with_content_streams: usize,
    pdf_pages_with_text_operators: usize,
    pdf_pages_with_decoded_text: usize,
    pdf_pages_with_image_xobjects: usize,
    pdf_decoded_text_characters: usize,
    pdf_files_with_low_alphanumeric_ratio: usize,
    pdf_extraction_statuses: BTreeMap<String, usize>,
    pdf_diagnosis_issues: BTreeMap<String, usize>,
    source_pages: usize,
    files_with_page_count: usize,
    scenes: usize,
    omitted_scenes: usize,
    characters: usize,
    paragraphs: usize,
    words: usize,
    element_counts: BTreeMap<String, usize>,
}

#[derive(serde::Serialize)]
struct ImportBatchDiagnostic {
    summary: ImportBatchSummary,
    results: Vec<ImportFileDiagnostic>,
}

fn diagnose_import_file(path: &Path) -> ImportFileDiagnostic {
    let path_string = path.to_string_lossy().into_owned();
    let input_limit_bytes = scrupulous_switcher::max_input_bytes(path) as u64;
    let bytes = match bounded_read(path, scrupulous_switcher::max_input_bytes(path)) {
        Ok(bytes) => bytes,
        Err(error) => {
            let detected_format =
                scrupulous_switcher::import_report::detected_format_name(path, &[]);
            let error = error.to_string();
            let quality_warnings =
                pdf_import_failure_warnings(path, &detected_format, None, None, &error);
            let diagnosis = pdf_import_diagnosis(
                &detected_format,
                None,
                None,
                Some(&error),
                None,
                &quality_warnings,
            );
            return ImportFileDiagnostic {
                detected_format,
                path: path_string,
                imported: false,
                screenplay_like: false,
                source_bytes: std::fs::metadata(path).ok().map(|metadata| metadata.len()),
                input_limit_bytes,
                source_pages: None,
                pdf_extraction: None,
                title: None,
                title_page_metadata: None,
                scenes: 0,
                omitted_scenes: 0,
                characters: 0,
                paragraphs: 0,
                words: 0,
                element_counts: BTreeMap::new(),
                diagnosis,
                conversion_limits: scrupulous_switcher::import_report::conversion_limits(
                    scrupulous_switcher::ImportFormat::AnySupported,
                    path,
                    &[],
                ),
                fdx_issues: Vec::new(),
                quality_warnings,
                error: Some(error),
            };
        }
    };
    let detected_format = scrupulous_switcher::import_report::detected_format_name(path, &bytes);
    let fdx_import = detected_format
        .starts_with("Final Draft")
        .then(|| scrupulous_switcher::fdx::read_bytes(&bytes));
    let fdx_issues = fdx_import
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map(|result| result.issues.clone())
        .unwrap_or_default();
    let pdf_analysis = scrupulous_switcher::pdf_import::extraction_diagnostics(&bytes);
    let conversion_limits = if fdx_import.is_some() {
        fdx_issues
            .iter()
            .filter(|issue| issue.class != "info")
            .map(|issue| issue.message.clone())
            .collect()
    } else {
        scrupulous_switcher::import_report::conversion_limits_with_pdf_diagnostics(
            scrupulous_switcher::ImportFormat::AnySupported,
            path,
            &bytes,
            pdf_analysis
                .as_ref()
                .map(|(pages, diagnostics)| (*pages, diagnostics)),
        )
    };
    let pdf_extraction = pdf_analysis.map(|(pages, diagnostics)| PdfExtractionDiagnostic {
        status: diagnostics.status(pages).to_owned(),
        encryption: diagnostics.encryption,
        creator: diagnostics.creator,
        creator_tool: diagnostics.creator_tool,
        producer: diagnostics.producer,
        detected_application: diagnostics.detected_application,
        recommended_method_order: diagnostics.recommended_method_order,
        source_detection_evidence: diagnostics.source_detection_evidence,
        pages_with_content_streams: diagnostics.pages_with_content_streams,
        pages_with_text_operators: diagnostics.pages_with_text_operators,
        pages_with_decoded_text: diagnostics.pages_with_decoded_text,
        pages_with_image_xobjects: diagnostics.pages_with_image_xobjects,
        decoded_text_characters: diagnostics.decoded_text_characters,
        non_whitespace_characters: diagnostics.non_whitespace_characters,
        alphanumeric_characters: diagnostics.alphanumeric_characters,
        alphanumeric_ratio: (diagnostics.non_whitespace_characters > 0).then(|| {
            diagnostics.alphanumeric_characters as f64
                / diagnostics.non_whitespace_characters as f64
        }),
        replacement_characters: diagnostics.replacement_characters,
        content_stream_filters: diagnostics.content_stream_filters,
    });
    let (source_pages, import_result) = if bytes.starts_with(b"%PDF") {
        match scrupulous_switcher::pdf_import::read_with_page_count(&bytes) {
            Ok((document, source_pages)) => (source_pages, Ok(document)),
            Err(error) => (
                scrupulous_switcher::pdf_import::page_count(&bytes),
                Err(error),
            ),
        }
    } else if let Some(Ok(result)) = fdx_import {
        (None, Ok(result.document))
    } else {
        (None, scrupulous_switcher::decode(path, &bytes))
    };

    match import_result {
        Ok(document) => {
            let scenes = document.scenes().len();
            let omitted_scenes = document
                .paragraphs
                .iter()
                .filter(|paragraph| paragraph.kind == Element::SceneHeading && paragraph.omitted)
                .count();
            let characters = document.characters().len();
            let paragraphs = document.paragraphs.len();
            let words = document.word_count();
            let mut element_counts = BTreeMap::new();
            for paragraph in &document.paragraphs {
                *element_counts
                    .entry(paragraph.kind.label().to_owned())
                    .or_insert(0) += 1;
            }
            let mut quality_warnings = Vec::new();
            if paragraphs == 0 {
                quality_warnings.push("No screenplay paragraphs were imported.".into());
            }
            if scenes == 0 {
                quality_warnings.push("No scene headings were detected.".into());
            }
            if characters == 0 {
                quality_warnings.push("No character cues were detected.".into());
            }
            if detected_format == "Screenplay PDF (.pdf)" && source_pages.is_none() {
                quality_warnings.push("The PDF page count could not be determined.".into());
            }
            if let Some(pdf) = &pdf_extraction {
                if pdf.alphanumeric_ratio.is_some_and(|ratio| ratio < 0.70) {
                    quality_warnings.push(format!(
                        "Only {:.0}% of extracted non-whitespace characters are letters or digits; possible garbled PDF font decoding.",
                        pdf.alphanumeric_ratio.unwrap_or_default() * 100.0
                    ));
                }
                if pdf.pages_with_decoded_text == 0 && pdf.pages_with_image_xobjects > 0 {
                    quality_warnings.push(
                        "No selectable text was decoded; imported wording may rely on OCR and should be reviewed.".into(),
                    );
                } else if pdf.pages_with_text_operators > 0 && pdf.pages_with_decoded_text == 0 {
                    quality_warnings.push(
                        "PDF text operators were found, but no readable text was decoded; inspect font mappings or text operators.".into(),
                    );
                } else if pdf.pages_with_decoded_text > 0
                    && source_pages.is_some_and(|pages| pdf.pages_with_decoded_text < pages)
                {
                    quality_warnings.push(format!(
                        "Readable text was decoded on {} of {} pages; some pages may be image-only or may use unsupported text encoding.",
                        pdf.pages_with_decoded_text,
                        source_pages.unwrap_or_default()
                    ));
                }
            }
            quality_warnings.extend(title_page_quality_warnings(&document));
            let diagnosis = pdf_import_diagnosis(
                &detected_format,
                source_pages,
                pdf_extraction.as_ref(),
                None,
                Some((scenes, characters, paragraphs, words)),
                &quality_warnings,
            );
            ImportFileDiagnostic {
                path: path_string,
                detected_format,
                imported: true,
                screenplay_like: scenes > 0 && words > 0,
                source_bytes: Some(bytes.len() as u64),
                input_limit_bytes,
                source_pages,
                pdf_extraction,
                title: (!document.title_page.title.trim().is_empty())
                    .then(|| document.title_page.title.clone()),
                title_page_metadata: Some(ImportTitlePageMetadata {
                    credit: document.title_page.credit.clone(),
                    author: document.title_page.author.clone(),
                    source: document.title_page.source.clone(),
                    draft_date: document.title_page.draft_date.clone(),
                    contact: document.title_page.contact.clone(),
                }),
                scenes,
                omitted_scenes,
                characters,
                paragraphs,
                words,
                element_counts,
                diagnosis,
                conversion_limits,
                fdx_issues,
                quality_warnings,
                error: None,
            }
        }
        Err(error) => {
            let error = error.to_string();
            let quality_warnings = pdf_import_failure_warnings(
                path,
                &detected_format,
                source_pages,
                pdf_extraction.as_ref(),
                &error,
            );
            let diagnosis = pdf_import_diagnosis(
                &detected_format,
                source_pages,
                pdf_extraction.as_ref(),
                Some(&error),
                None,
                &quality_warnings,
            );
            ImportFileDiagnostic {
                path: path_string,
                detected_format,
                imported: false,
                screenplay_like: false,
                source_bytes: Some(bytes.len() as u64),
                input_limit_bytes,
                source_pages,
                pdf_extraction,
                title: None,
                title_page_metadata: None,
                scenes: 0,
                omitted_scenes: 0,
                characters: 0,
                paragraphs: 0,
                words: 0,
                element_counts: BTreeMap::new(),
                diagnosis,
                conversion_limits,
                fdx_issues,
                quality_warnings,
                error: Some(error),
            }
        }
    }
}

fn pdf_import_failure_warnings(
    path: &Path,
    detected_format: &str,
    source_pages: Option<usize>,
    extraction: Option<&PdfExtractionDiagnostic>,
    error: &str,
) -> Vec<String> {
    let is_pdf = detected_format.to_ascii_lowercase().contains("pdf")
        || path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"));
    if !is_pdf {
        return Vec::new();
    }

    let mut warnings = Vec::new();
    if error.contains("exceeds") {
        warnings.push("The input exceeds this format's import size limit.".into());
    } else if source_pages.is_none() {
        warnings.push("The PDF page tree could not be read; its page count is unknown.".into());
    }
    if error.contains("Element text is too long or contains a null character") {
        warnings.push(
            "PDF text extraction produced a null character or an oversized paragraph; inspect its font mapping and text streams.".into(),
        );
    } else if error.contains("no body paragraphs remained after title-page") {
        if let Some(extraction) = extraction {
            warnings.push(format!(
                "Selectable text was decoded on {} pages, but no body paragraphs remained after title-page/front-matter handling; verify whether the PDF is title-only or its script pages were misclassified.",
                extraction.pages_with_decoded_text
            ));
        } else {
            warnings.push(
                "No body paragraphs remained after title-page/front-matter handling; verify the PDF's page structure.".into(),
            );
        }
    } else if error.contains("no screenplay text that Scrupulous can extract") {
        if let Some(extraction) = extraction {
            if extraction.pages_with_text_operators > 0 {
                if extraction.pages_with_image_xobjects > 0 {
                    warnings.push(
                        "The PDF has no readable selectable text; scanned-page OCR may be needed or limited by the image encoding.".into(),
                    );
                } else {
                    warnings.push(format!(
                        "Text operators occur on {} pages, but Scrupulous decoded no readable text; investigate font encoding or text operator coverage.",
                        extraction.pages_with_text_operators
                    ));
                }
            } else if source_pages.is_some_and(|pages| {
                extraction.pages_with_image_xobjects.saturating_mul(2) >= pages
            }) {
                warnings.push(format!(
                    "Image XObjects occur on {} of {} pages, consistent with a scanned or image-heavy PDF. OCR supports directly embedded JPEG and CCITT Group 4 scans; other image encodings may not be recognized.",
                    extraction.pages_with_image_xobjects,
                    source_pages.unwrap_or_default()
                ));
            } else if extraction.pages_with_content_streams > 0 {
                warnings.push(
                    "PDF content streams exist, but no supported text operators were found; inspect compression or page content representation.".into(),
                );
            } else {
                warnings.push(
                    "No supported text operators or content streams were found; the PDF may be image-only or use an unsupported page structure. Scanned-page OCR is limited to directly embedded JPEG and CCITT Group 4 images.".into(),
                );
            }
        } else {
            warnings.push(
                "No selectable screenplay text was found; scanned-page OCR is limited to directly embedded JPEG and CCITT Group 4 images.".into(),
            );
        }
    }
    if let Some(extraction) = extraction
        && extraction
            .alphanumeric_ratio
            .is_some_and(|ratio| ratio < 0.70)
    {
        warnings.push(format!(
            "Only {:.0}% of extracted non-whitespace characters are letters or digits; possible garbled PDF font decoding.",
            extraction.alphanumeric_ratio.unwrap_or_default() * 100.0
        ));
    }
    warnings
}

fn pdf_import_diagnosis(
    detected_format: &str,
    source_pages: Option<usize>,
    extraction: Option<&PdfExtractionDiagnostic>,
    error: Option<&str>,
    counts: Option<(usize, usize, usize, usize)>,
    quality_warnings: &[String],
) -> Option<ImportDiagnosis> {
    if !detected_format.to_ascii_lowercase().contains("pdf") {
        return None;
    }

    if let Some(error) = error {
        if error.contains("cannot currently decrypt") {
            return Some(make_import_diagnosis(
                "This PDF is encrypted with a method Scrupulous cannot currently decrypt.",
                vec![error.to_owned()],
                &["crates/switcher/src/formats/documents/pdf_import/pdf_structure/encryption.rs"],
            ));
        }
        if error.contains("exceeds") {
            return Some(make_import_diagnosis(
                "The PDF exceeds the importer size limit.",
                vec![error.to_owned()],
                &["crates/switcher/src/formats/documents/pdf_import/import.rs"],
            ));
        }
        if error.contains("File is not a valid PDF") {
            return Some(make_import_diagnosis(
                "The file was identified as PDF by its extension, but its header is not a PDF header.",
                vec![error.to_owned()],
                &["crates/switcher/src/formats/documents/pdf_import/import.rs"],
            ));
        }
        if error.contains("Element text is too long or contains a null character") {
            return Some(make_import_diagnosis(
                "Decoded PDF text contains invalid or oversized paragraph content.",
                vec![error.to_owned()],
                &[
                    "crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_show.rs",
                    "crates/switcher/src/formats/documents/pdf_import/fonts/glyph_decode.rs",
                    "crates/switcher/src/formats/documents/pdf_import/import/paragraphs.rs",
                ],
            ));
        }
        if error.contains("no body paragraphs remained after title-page") {
            let mut evidence = vec![error.to_owned()];
            if let Some(extraction) = extraction {
                evidence.push(format!(
                    "Readable text was decoded on {} pages.",
                    extraction.pages_with_decoded_text
                ));
            }
            return Some(make_import_diagnosis(
                "Readable text did not survive front-matter detection and screenplay paragraph assembly.",
                evidence,
                &[
                    "crates/switcher/src/formats/documents/pdf_import/import/front_matter.rs",
                    "crates/switcher/src/formats/documents/pdf_import/line_layout/page_filtering.rs",
                    "crates/switcher/src/formats/documents/pdf_import/import/paragraphs.rs",
                ],
            ));
        }
        if error.contains("no screenplay text that Scrupulous can extract") {
            return Some(diagnose_pdf_extraction(extraction, source_pages));
        }
    }

    if let Some(extraction) = extraction {
        match extraction.status.as_str() {
            "encrypted_pdf_unsupported" => {
                let mut evidence =
                    vec!["PDF diagnostics detected an encryption dictionary.".into()];
                if let Some(encryption) = &extraction.encryption {
                    evidence.push(format!("Encryption mode: {encryption}."));
                }
                return Some(make_import_diagnosis(
                    "This PDF is encrypted with a method Scrupulous cannot currently decrypt.",
                    evidence,
                    &[
                        "crates/switcher/src/formats/documents/pdf_import/pdf_structure/encryption.rs",
                    ],
                ));
            }
            "page_tree_unavailable" => {
                return Some(make_import_diagnosis(
                    "The PDF page tree could not be read, so page extraction could not start.",
                    vec!["PDF diagnostics report page_tree_unavailable.".into()],
                    &[
                        "crates/switcher/src/formats/documents/pdf_import/pdf_structure/objects.rs",
                        "crates/switcher/src/formats/documents/pdf_import/pdf_structure/pages.rs",
                    ],
                ));
            }
            "text_operators_without_decodable_text" => {
                return Some(diagnose_pdf_extraction(Some(extraction), source_pages));
            }
            "content_streams_without_recognized_text_operators"
            | "no_text_operators_image_content_present"
            | "no_text_content_streams" => {
                return Some(diagnose_pdf_extraction(Some(extraction), source_pages));
            }
            "partial_text_extraction" => {
                let mut evidence = vec![format!(
                    "Readable text was decoded on {} of {} pages with text streams.",
                    extraction.pages_with_decoded_text, extraction.pages_with_text_operators
                )];
                if let Some(pages) = source_pages {
                    evidence.push(format!("The PDF contains {pages} pages total."));
                }
                return Some(make_import_diagnosis(
                    "Text extraction is incomplete; some pages or streams may use unsupported resources, operators, or font encodings.",
                    evidence,
                    &[
                        "crates/switcher/src/formats/documents/pdf_import/pdf_structure/resources.rs",
                        "crates/switcher/src/formats/documents/pdf_import/pdf_structure/filters.rs",
                        "crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_show.rs",
                        "crates/switcher/src/formats/documents/pdf_import/fonts/glyph_decode.rs",
                    ],
                ));
            }
            _ => {}
        }

        if let Some(ratio) = extraction.alphanumeric_ratio.filter(|ratio| *ratio < 0.70) {
            return Some(make_import_diagnosis(
                "Decoded text contains unusually few letters and digits; font decoding is a likely problem.",
                vec![format!(
                    "Alphanumeric ratio is {:.0}% (threshold: 70%).",
                    ratio * 100.0
                )],
                &[
                    "crates/switcher/src/formats/documents/pdf_import/fonts/font_info.rs",
                    "crates/switcher/src/formats/documents/pdf_import/fonts/cmap.rs",
                    "crates/switcher/src/formats/documents/pdf_import/fonts/glyph_decode.rs",
                    "crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_show.rs",
                ],
            ));
        }
    }

    if let Some((scenes, characters, paragraphs, words)) = counts {
        if paragraphs == 0 {
            return Some(make_import_diagnosis(
                "PDF text was imported, but no screenplay paragraphs were produced.",
                vec!["The imported document contains zero paragraphs.".into()],
                &[
                    "crates/switcher/src/formats/documents/pdf_import/import/front_matter.rs",
                    "crates/switcher/src/formats/documents/pdf_import/line_layout/page_filtering.rs",
                    "crates/switcher/src/formats/documents/pdf_import/import/paragraphs.rs",
                ],
            ));
        }
        if scenes == 0 && words > 0 {
            return Some(make_import_diagnosis(
                "Text imported, but no scene headings were recognized.",
                vec![format!(
                    "Imported {words} words across {paragraphs} paragraphs, with zero scenes."
                )],
                &[
                    "crates/switcher/src/formats/documents/pdf_import/screenplay/scene_heading.rs",
                    "crates/switcher/src/formats/documents/pdf_import/screenplay/line_classification.rs",
                    "crates/switcher/src/formats/documents/pdf_import/import/paragraphs.rs",
                ],
            ));
        }
        if characters == 0 && words > 0 {
            return Some(make_import_diagnosis(
                "Screenplay text imported, but no character cues were recognized.",
                vec![format!(
                    "Imported {words} words across {paragraphs} paragraphs, with zero characters."
                )],
                &[
                    "crates/switcher/src/formats/documents/pdf_import/screenplay/character.rs",
                    "crates/switcher/src/formats/documents/pdf_import/screenplay/line_classification.rs",
                    "crates/switcher/src/formats/documents/pdf_import/import/paragraphs.rs",
                ],
            ));
        }
    }

    if quality_warnings.iter().any(|warning| {
        warning.contains("title")
            || warning.contains("author field")
            || warning.contains("draft/date field")
    }) {
        return Some(make_import_diagnosis(
            "Imported screenplay content looks usable, but title-page metadata may be misclassified.",
            quality_warnings
                .iter()
                .filter(|warning| {
                    warning.contains("title")
                        || warning.contains("author field")
                        || warning.contains("draft/date field")
                })
                .cloned()
                .collect(),
            &[
                "crates/switcher/src/formats/documents/pdf_import/title_page/fields.rs",
                "crates/switcher/src/formats/documents/pdf_import/title_page/pdf_info.rs",
                "crates/switcher/src/formats/documents/pdf_import/import/front_matter.rs",
            ],
        ));
    }

    None
}

fn diagnose_pdf_extraction(
    extraction: Option<&PdfExtractionDiagnostic>,
    source_pages: Option<usize>,
) -> ImportDiagnosis {
    let Some(extraction) = extraction else {
        return make_import_diagnosis(
            "No PDF extraction signals were available; check PDF structure and page discovery first.",
            vec!["No extraction diagnostic was produced for this PDF.".into()],
            &[
                "crates/switcher/src/formats/documents/pdf_import/pdf_structure/objects.rs",
                "crates/switcher/src/formats/documents/pdf_import/pdf_structure/pages.rs",
            ],
        );
    };

    match extraction.status.as_str() {
        "page_tree_unavailable" => make_import_diagnosis(
            "The PDF page tree could not be read, so page extraction could not start.",
            vec!["PDF diagnostics report page_tree_unavailable.".into()],
            &[
                "crates/switcher/src/formats/documents/pdf_import/pdf_structure/objects.rs",
                "crates/switcher/src/formats/documents/pdf_import/pdf_structure/pages.rs",
            ],
        ),
        "no_text_operators_image_content_present" => {
            let mut evidence = vec![format!(
                "No text-bearing streams were extracted; image XObjects were found on {} pages.",
                extraction.pages_with_image_xobjects
            )];
            if let Some(pages) = source_pages {
                evidence.push(format!("The PDF contains {pages} pages total."));
            }
            make_import_diagnosis(
                "This PDF may be scanned or image-heavy; the importer found no selectable text to extract. Verify image and page-resource discovery or provide a PDF with a text layer.",
                evidence,
                &[
                    "crates/switcher/src/formats/documents/pdf_import/pdf_structure/resources.rs",
                    "crates/switcher/src/formats/documents/pdf_import/import/pdf_pages.rs",
                ],
            )
        }
        "content_streams_without_recognized_text_operators" => {
            let likely_vector_outlines = extraction.pages_with_image_xobjects == 0;
            let mut evidence = vec![format!(
                "Content streams were referenced on {} pages; no readable text was decoded.",
                extraction.pages_with_content_streams
            )];
            if likely_vector_outlines {
                evidence.push(
                    "No image XObjects were found; some PDFs paint letter shapes as vector paths instead of storing text.".into(),
                );
            }
            make_import_diagnosis(
                if likely_vector_outlines {
                    "The PDF may draw its letters as vector outlines. Desktop import can render these pages through Poppler's pdftoppm when installed."
                } else {
                    "PDF content streams exist, but the importer did not find supported text-showing operators."
                },
                evidence,
                &[
                    "crates/switcher/src/formats/documents/pdf_import/import/pdf_pages.rs",
                    "crates/switcher/src/formats/documents/pdf_import/ocr.rs",
                    "crates/switcher/src/formats/documents/pdf_import/pdf_structure/filters.rs",
                    "crates/switcher/src/formats/documents/pdf_import/pdf_structure/streams.rs",
                    "crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_position.rs",
                    "crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_show.rs",
                ],
            )
        }
        "text_operators_without_decodable_text" => make_import_diagnosis(
            if extraction.pages_with_image_xobjects > 0 {
                "The PDF has image content but no readable selectable text; scanned-page OCR may be needed or limited by the image encoding."
            } else {
                "Text-bearing streams were found, but no readable glyphs were decoded; font mappings or text-show handling are likely suspects."
            },
            vec![format!(
                "Text-bearing streams were found on {} pages; decoded text was found on zero pages. Image XObjects were found on {} pages.",
                extraction.pages_with_text_operators, extraction.pages_with_image_xobjects
            )],
            if extraction.pages_with_image_xobjects > 0 {
                &[
                    "crates/switcher/src/formats/documents/pdf_import/pdf_structure/resources/xobjects.rs",
                    "crates/switcher/src/formats/documents/pdf_import/ocr.rs",
                    "crates/switcher/src/formats/documents/pdf_import/import/pdf_pages.rs",
                ]
            } else {
                &[
                    "crates/switcher/src/formats/documents/pdf_import/fonts/font_info.rs",
                    "crates/switcher/src/formats/documents/pdf_import/fonts/cmap.rs",
                    "crates/switcher/src/formats/documents/pdf_import/fonts/glyph_decode.rs",
                    "crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_show.rs",
                ]
            },
        ),
        "text_extracted" | "partial_text_extraction" => make_import_diagnosis(
            "Readable text exists, but the screenplay importer could not assemble a document from it.",
            vec![format!(
                "Readable text was decoded on {} pages.",
                extraction.pages_with_decoded_text
            )],
            &[
                "crates/switcher/src/formats/documents/pdf_import/line_layout/page_filtering.rs",
                "crates/switcher/src/formats/documents/pdf_import/import/front_matter.rs",
                "crates/switcher/src/formats/documents/pdf_import/screenplay/line_classification.rs",
                "crates/switcher/src/formats/documents/pdf_import/import/paragraphs.rs",
            ],
        ),
        _ => make_import_diagnosis(
            "No text-bearing streams were extracted; inspect page content references and resources.",
            vec![format!(
                "Content streams were found on {} pages; decoded text was found on zero pages.",
                extraction.pages_with_content_streams
            )],
            &[
                "crates/switcher/src/formats/documents/pdf_import/pdf_structure/pages.rs",
                "crates/switcher/src/formats/documents/pdf_import/pdf_structure/resources.rs",
                "crates/switcher/src/formats/documents/pdf_import/pdf_structure/objects.rs",
            ],
        ),
    }
}

fn make_import_diagnosis(
    likely_issue: &str,
    evidence: Vec<String>,
    suggested_files: &[&str],
) -> ImportDiagnosis {
    ImportDiagnosis {
        likely_issue: likely_issue.to_owned(),
        evidence,
        suggested_files: suggested_files
            .iter()
            .map(|path| (*path).to_owned())
            .collect(),
    }
}

fn title_page_quality_warnings(document: &Document) -> Vec<String> {
    let mut warnings = Vec::new();
    let title = document.title_page.title.to_ascii_uppercase();
    if title.trim().is_empty() || title.trim() == "UNTITLED SCREENPLAY" {
        warnings.push("No usable screenplay title was extracted.".into());
    }
    let title_lines = title.lines();
    let has_revision_legend = title_lines.clone().any(|line| {
        line.contains("PAGES")
            && ["WHITE", "BLUE", "PINK", "YELLOW", "GREEN", "GOLD", "BUFF"]
                .iter()
                .any(|color| line.contains(color))
    });
    if title.contains("PROD #")
        || title.contains("DIRECTED BY")
        || title.contains("PRODUCTION DRAFT")
        || title.contains("REVISIONS")
        || has_revision_legend
    {
        warnings.push(
            "The imported title includes a production identifier, credit, or revision legend; verify the title-page extraction.".into(),
        );
    }

    let author_lines: Vec<&str> = document.title_page.author.lines().collect();
    if author_lines.iter().any(|line| {
        let upper = line.trim().to_ascii_uppercase();
        upper.starts_with("DIRECTED BY")
            || upper.starts_with("PRODUCED BY")
            || upper.starts_with("MUSIC BY")
    }) {
        warnings.push("The author field includes a non-writer credit.".into());
    }
    if author_lines.iter().any(|line| looks_like_date_line(line)) {
        warnings.push("The author field contains a date-like line.".into());
    }
    if !document.title_page.draft_date.is_empty()
        && !document
            .title_page
            .draft_date
            .chars()
            .any(|character| character.is_ascii_digit())
    {
        warnings.push(
            "The draft/date field has no numeric date and may contain a misclassified label."
                .into(),
        );
    }
    warnings
}

fn looks_like_date_line(line: &str) -> bool {
    let digit_count = line
        .chars()
        .filter(|character| character.is_ascii_digit())
        .count();
    if digit_count < 4 {
        return false;
    }
    let has_numeric_date_separator =
        line.matches('/').count() >= 2 || line.matches('-').count() >= 2;
    let lower = line.to_ascii_lowercase();
    let has_month = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ]
    .iter()
    .any(|month| lower.contains(month));
    has_numeric_date_separator || has_month
}

fn diagnose_imports(paths: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if paths.is_empty() {
        return Err(format!("diagnose-imports requires at least one input file.\n{HELP}").into());
    }
    let results: Vec<_> = paths
        .iter()
        .map(|path| diagnose_import_file(Path::new(path)))
        .collect();
    let mut element_counts = BTreeMap::new();
    let mut pdf_extraction_statuses = BTreeMap::new();
    let mut pdf_diagnosis_issues = BTreeMap::new();
    for result in &results {
        for (label, count) in &result.element_counts {
            *element_counts.entry(label.clone()).or_insert(0) += count;
        }
        if let Some(pdf) = &result.pdf_extraction {
            *pdf_extraction_statuses
                .entry(pdf.status.clone())
                .or_insert(0) += 1;
        }
        if let Some(diagnosis) = &result.diagnosis {
            *pdf_diagnosis_issues
                .entry(diagnosis.likely_issue.clone())
                .or_insert(0) += 1;
        }
    }
    let summary = ImportBatchSummary {
        files: results.len(),
        imported: results.iter().filter(|result| result.imported).count(),
        failed: results.iter().filter(|result| !result.imported).count(),
        screenplay_like: results
            .iter()
            .filter(|result| result.screenplay_like)
            .count(),
        imported_not_screenplay_like: results
            .iter()
            .filter(|result| result.imported && !result.screenplay_like)
            .count(),
        files_over_input_limit: results
            .iter()
            .filter(|result| {
                result
                    .source_bytes
                    .is_some_and(|size| size > result.input_limit_bytes)
            })
            .count(),
        pdf_files_analyzed: results
            .iter()
            .filter(|result| result.pdf_extraction.is_some())
            .count(),
        pdf_pages_with_content_streams: results
            .iter()
            .filter_map(|result| result.pdf_extraction.as_ref())
            .map(|pdf| pdf.pages_with_content_streams)
            .sum(),
        pdf_pages_with_text_operators: results
            .iter()
            .filter_map(|result| result.pdf_extraction.as_ref())
            .map(|pdf| pdf.pages_with_text_operators)
            .sum(),
        pdf_pages_with_decoded_text: results
            .iter()
            .filter_map(|result| result.pdf_extraction.as_ref())
            .map(|pdf| pdf.pages_with_decoded_text)
            .sum(),
        pdf_pages_with_image_xobjects: results
            .iter()
            .filter_map(|result| result.pdf_extraction.as_ref())
            .map(|pdf| pdf.pages_with_image_xobjects)
            .sum(),
        pdf_decoded_text_characters: results
            .iter()
            .filter_map(|result| result.pdf_extraction.as_ref())
            .map(|pdf| pdf.decoded_text_characters)
            .sum(),
        pdf_files_with_low_alphanumeric_ratio: results
            .iter()
            .filter_map(|result| result.pdf_extraction.as_ref())
            .filter(|pdf| pdf.alphanumeric_ratio.is_some_and(|ratio| ratio < 0.70))
            .count(),
        pdf_extraction_statuses,
        pdf_diagnosis_issues,
        source_pages: results
            .iter()
            .filter_map(|result| result.source_pages)
            .sum(),
        files_with_page_count: results
            .iter()
            .filter(|result| result.source_pages.is_some())
            .count(),
        scenes: results.iter().map(|result| result.scenes).sum(),
        omitted_scenes: results.iter().map(|result| result.omitted_scenes).sum(),
        characters: results.iter().map(|result| result.characters).sum(),
        paragraphs: results.iter().map(|result| result.paragraphs).sum(),
        words: results.iter().map(|result| result.words).sum(),
        element_counts,
    };
    print_json(&ImportBatchDiagnostic { summary, results })
}

fn write_fdx_export(
    document: &Document,
    format: scrupulous_switcher::ExportFormat,
    recalculate_scenes: bool,
) -> Result<scrupulous_switcher::fdx::FdxWriteResult, Box<dyn std::error::Error>> {
    if !format.supports_document_kind(document.kind) {
        return Err(format!(
            "{} export is not supported for {} documents.",
            format.label(),
            document.kind.label()
        )
        .into());
    }
    let export_document = scrupulous_switcher::typography::export_document(document)?;
    Ok(scrupulous_switcher::fdx::write_format_with_report(
        export_document.as_ref(),
        format,
        recalculate_scenes,
    )?)
}

fn encode_fdx_with_warnings(
    document: &Document,
    format: scrupulous_switcher::ExportFormat,
    recalculate_scenes: bool,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let result = write_fdx_export(document, format, recalculate_scenes)?;
    // Keep portability warnings on stderr so they never mix with FDX bytes sent to stdout.
    for issue in &result.issues {
        eprintln!("FDX export warning: {}", issue.message);
    }
    Ok(result.xml.into_bytes())
}

fn write_png_pages(
    output: &str,
    document: &scrupulous_studio_doc::Document,
) -> Result<(), Box<dyn std::error::Error>> {
    let pages = scrupulous_studio_ui::snapshot::render_document_png_pages(document)?;
    if pages.is_empty() {
        return Err("There are no pages to export as PNG images".into());
    }
    if output == "-" {
        if pages.len() != 1 {
            return Err("PNG export to stdout requires a one-page document".into());
        }
        io::stdout().lock().write_all(&pages[0])?;
        return Ok(());
    }

    let mut output_path = PathBuf::from(output);
    if output_path
        .extension()
        .is_none_or(|extension| extension != "png")
    {
        output_path.set_extension("png");
    }
    let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = output_path
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "Screenplay".into());
    let has_title_page = document.include_title_page;
    for (index, bytes) in pages.iter().enumerate() {
        let path = if pages.len() == 1 {
            output_path.clone()
        } else {
            let name = if has_title_page && index == 0 {
                format!("{stem} - Title Page.png")
            } else {
                let number = if has_title_page { index } else { index + 1 };
                format!("{stem} - Page {number:03}.png")
            };
            parent.join(name)
        };
        scrupulous_studio_engine::io::atomic_write(&path, bytes)?;
    }
    Ok(())
}

fn write_cbz_pages(
    output: &str,
    document: &scrupulous_studio_doc::Document,
) -> Result<(), Box<dyn std::error::Error>> {
    let pages = scrupulous_studio_ui::snapshot::render_document_png_pages(document)?;
    let bytes = scrupulous_switcher::cbz::write_webp_pages(&pages)?;
    if output == "-" {
        io::stdout().lock().write_all(&bytes)?;
        return Ok(());
    }
    let mut output_path = PathBuf::from(output);
    if output_path
        .extension()
        .is_none_or(|extension| extension != "cbz")
    {
        output_path.set_extension("cbz");
    }
    scrupulous_studio_engine::io::atomic_write(&output_path, &bytes)?;
    Ok(())
}

fn write_page_images_zip(
    output: &str,
    document: &scrupulous_studio_doc::Document,
    source_filename_stem: Option<&str>,
    format: scrupulous_switcher::page_images_zip::PageImageFormat,
) -> Result<(), Box<dyn std::error::Error>> {
    let pages = scrupulous_studio_ui::snapshot::render_document_png_pages(document)?;
    let script_name = scrupulous_switcher::page_images_zip::script_name(
        source_filename_stem,
        &document.title_page.title,
    );
    let bytes = scrupulous_switcher::page_images_zip::write_pages(&pages, &script_name, format)?;
    if output == "-" {
        io::stdout().lock().write_all(&bytes)?;
        return Ok(());
    }
    let mut output_path = PathBuf::from(output);
    if output_path
        .extension()
        .is_none_or(|extension| extension != "zip")
    {
        output_path.set_extension("zip");
    }
    scrupulous_studio_engine::io::atomic_write(&output_path, &bytes)?;
    Ok(())
}

fn write_svg_pages_zip(
    output: &str,
    document: &scrupulous_studio_doc::Document,
    source_filename_stem: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let script_name = scrupulous_switcher::page_images_zip::script_name(
        source_filename_stem,
        &document.title_page.title,
    );
    let bytes = scrupulous_switcher::page_images_zip::write_svg_pages(document, &script_name)?;
    if output == "-" {
        io::stdout().lock().write_all(&bytes)?;
        return Ok(());
    }
    let mut output_path = PathBuf::from(output);
    if output_path
        .extension()
        .is_none_or(|extension| extension != "zip")
    {
        output_path.set_extension("zip");
    }
    scrupulous_studio_engine::io::atomic_write(&output_path, &bytes)?;
    Ok(())
}

fn convert(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let options = parse_convert_options(args)?;
    let input = options.input.as_deref().ok_or("Missing conversion input")?;
    let output = options
        .output
        .as_deref()
        .ok_or("Missing conversion output")?;
    let from_extension = options
        .from_format
        .as_deref()
        .map(input_extension)
        .transpose()?;
    let to_format = options
        .to_format
        .as_deref()
        .map(output_format)
        .transpose()?;
    if options.recalculate_fdx_scenes
        && !to_format.map_or_else(
            || scrupulous_switcher::extension(Path::new(output)) == "fdx",
            scrupulous_switcher::ExportFormat::is_fdx,
        )
    {
        return Err("--recalculate-fdx-scenes requires FDX output".into());
    }

    let document = if input == "-" {
        let mut bytes = Vec::new();
        let max_bytes = scrupulous_switcher::MAX_PDF_IMPORT_BYTES;
        io::stdin()
            .take(max_bytes as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > max_bytes {
            return Err(format!("Input exceeds {} MiB limit", max_bytes / (1024 * 1024)).into());
        }
        if let Some(extension) = from_extension {
            let hint = PathBuf::from(format!("stdin.{extension}"));
            scrupulous_switcher::decode(&hint, &bytes)?
        } else {
            scrupulous_switcher::sniff_and_decode(&bytes, None)?
        }
    } else {
        let path = Path::new(input);
        if path.is_dir() {
            if from_extension.is_some_and(|extension| extension != "scriv") {
                return Err("Directory input is only supported for Scrivener projects".into());
            }
            scrupulous_studio_engine::io::read(path)?
        } else if let Some(extension) = from_extension {
            // The synthetic path selects the suffix but also supplies the stem for formats
            // that derive titles from filenames. Pass format and source path independently
            // if the override needs to preserve a title based on the original filename.
            let hint = path.with_file_name(format!("input.{extension}"));
            let max_bytes = if extension == "pdf" {
                scrupulous_switcher::MAX_PDF_IMPORT_BYTES
            } else {
                scrupulous_switcher::max_input_bytes(path)
            };
            scrupulous_switcher::decode(&hint, &bounded_read(path, max_bytes)?)?
        } else {
            scrupulous_studio_engine::io::read(path)?
        }
    };

    if let Some(format) = to_format {
        // Page image output uses the Studio renderer. PNG and CBZ are reachable by filename
        // suffix below. Exposing them through `--to` also requires aliases in `output_format`
        // and coverage for the single-page PNG restriction on stdout.
        if format == scrupulous_switcher::ExportFormat::Png {
            write_png_pages(output, &document)?;
            return Ok(());
        }
        if format == scrupulous_switcher::ExportFormat::Cbz {
            write_cbz_pages(output, &document)?;
            return Ok(());
        }
        if format == scrupulous_switcher::ExportFormat::ZipSvg {
            let source_filename_stem = if input == "-" {
                None
            } else {
                Path::new(input)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
            };
            write_svg_pages_zip(output, &document, source_filename_stem.as_deref())?;
            return Ok(());
        }
        if let Some(image_format) = format.page_image_archive_format() {
            let source_filename_stem = if input == "-" {
                None
            } else {
                Path::new(input)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
            };
            write_page_images_zip(
                output,
                &document,
                source_filename_stem.as_deref(),
                image_format,
            )?;
            return Ok(());
        }
        let bytes = if format.is_fdx() {
            encode_fdx_with_warnings(&document, format, options.recalculate_fdx_scenes)?
        } else {
            scrupulous_switcher::encode_format(format, &document)?
        };
        if output == "-" {
            io::stdout().lock().write_all(&bytes)?;
        } else {
            scrupulous_studio_engine::io::atomic_write(Path::new(output), &bytes)?;
        }
    } else if scrupulous_switcher::extension(Path::new(output)) == "png" {
        write_png_pages(output, &document)?;
    } else if scrupulous_switcher::extension(Path::new(output)) == "cbz" {
        write_cbz_pages(output, &document)?;
    } else if scrupulous_switcher::extension(Path::new(output)) == "fdx" {
        let bytes = encode_fdx_with_warnings(
            &document,
            scrupulous_switcher::ExportFormat::FinalDraft,
            options.recalculate_fdx_scenes,
        )?;
        scrupulous_studio_engine::io::atomic_write(Path::new(output), &bytes)?;
    } else {
        scrupulous_studio_engine::io::write(Path::new(output), &document)?;
    }
    Ok(())
}

fn pdf_to_fountain_batch(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() != 2 {
        return Err("Usage: scrupulous-studio-cli pdf-to-fountain INPUT_DIR OUTPUT_DIR".into());
    }
    let input_dir = Path::new(&args[0]);
    let output_dir = Path::new(&args[1]);
    if !input_dir.is_dir() {
        return Err(format!(
            "PDF input directory does not exist: {}",
            input_dir.display()
        )
        .into());
    }
    let mut inputs = std::fs::read_dir(input_dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    inputs.retain(|path| {
        path.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
    });
    inputs.sort();
    if inputs.is_empty() {
        return Err(format!("No PDF files found in {}", input_dir.display()).into());
    }
    std::fs::create_dir_all(output_dir)?;

    let mut converted = 0usize;
    let mut failures = Vec::new();
    for input in &inputs {
        let filename = input
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| input.display().to_string());
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let bytes = bounded_read(input, scrupulous_switcher::MAX_PDF_IMPORT_BYTES)?;
            let mut document = scrupulous_switcher::pdf_import::read(&bytes)?;
            if let Some(filename_title) = screenplay_title_from_pdf_filename(input)
                && (!screenplay_title_matches_filename(&document.title_page.title, &filename_title)
                    || normalize_pdf_filename_apostrophes(&document.title_page.title)
                        != document.title_page.title)
            {
                document.title_page.title = filename_title;
                document.include_title_page = true;
            }
            let fountain = scrupulous_switcher::fountain::write(&document);
            let mut output_stem = input
                .file_stem()
                .ok_or("PDF filename has no stem")?
                .to_string_lossy()
                .into_owned();
            if output_stem.to_ascii_lowercase().ends_with(".pdf") {
                output_stem.truncate(output_stem.len() - ".pdf".len());
            }
            let output = output_dir.join(format!("{output_stem}.fountain"));
            scrupulous_studio_engine::io::atomic_write(&output, fountain.as_bytes())?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                converted += 1;
                println!("Converted  {filename}");
            }
            Err(error) => {
                eprintln!("Failed     {filename}: {error}");
                failures.push(filename);
            }
        }
    }
    println!(
        "Converted {converted}/{} PDFs; {} failed.",
        inputs.len(),
        failures.len()
    );
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} PDF screenplay(s) could not be converted",
            failures.len()
        )
        .into())
    }
}

fn screenplay_title_from_pdf_filename(path: &Path) -> Option<String> {
    let mut title = path.file_stem()?.to_string_lossy().trim().to_owned();
    let digit_end = title
        .char_indices()
        .take_while(|(_, character)| character.is_ascii_digit())
        .map(|(index, character)| index + character.len_utf8())
        .last();
    if let Some(end) = digit_end {
        title = title[end..]
            .trim_start_matches(|character: char| {
                character.is_whitespace() || matches!(character, '-' | '–' | '—' | '_' | '.')
            })
            .to_owned();
    }
    title = strip_pdf_filename_notes(title);
    if title.to_ascii_lowercase().ends_with("_compressed") {
        title.truncate(title.len() - "_compressed".len());
    }
    title = strip_pdf_filename_date_suffix(title);
    if let Some(open) = title.rfind(" (")
        && title.ends_with(')')
        && looks_like_pdf_filename_author(&title[open + 2..title.len() - 1])
    {
        title.truncate(open);
    }
    let lower = title.to_ascii_lowercase();
    if let Some(separator) = lower.rfind(" by ") {
        title.truncate(separator);
    } else {
        let separator = [" - ", " – ", " — "]
            .into_iter()
            .filter_map(|separator| title.rfind(separator).map(|index| (index, separator)))
            .max_by_key(|(index, _)| *index);
        if let Some((index, separator)) = separator {
            let author = &title[index + separator.len()..];
            if looks_like_pdf_filename_author(author) {
                title.truncate(index);
            }
        }
        title = strip_underscored_pdf_filename_author(&title);
    }
    title = strip_hyphenated_pdf_filename_author(&title);
    let title = title.trim().trim_matches('-').trim();
    let title = normalize_pdf_filename_apostrophes(title);
    (!title.is_empty()).then(|| title.to_owned())
}

fn normalize_pdf_filename_apostrophes(title: &str) -> String {
    let mut normalized = String::with_capacity(title.len());
    for (index, character) in title.char_indices() {
        if character == '_' {
            let previous_is_letter = title[..index]
                .chars()
                .next_back()
                .is_some_and(char::is_alphabetic);
            let contraction = title[index + 1..]
                .chars()
                .take_while(|character| character.is_alphabetic())
                .flat_map(char::to_uppercase)
                .collect::<String>();
            if previous_is_letter
                && matches!(
                    contraction.as_str(),
                    "S" | "RE" | "VE" | "LL" | "D" | "T" | "M"
                )
            {
                normalized.push('\'');
                continue;
            }
        }
        normalized.push(character);
    }
    normalized
}

fn looks_like_pdf_filename_author(text: &str) -> bool {
    let words = text
        .split(|character: char| {
            character.is_whitespace() || matches!(character, ',' | '&' | ';' | '_')
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    (2..=6).contains(&words.len())
        && words
            .first()
            .is_some_and(|word| word.chars().count() > 1 || word.contains('.'))
        && words.iter().all(|word| {
            if is_pdf_filename_name_particle(word) {
                return true;
            }
            let mut characters = word.chars();
            characters.next().is_some_and(char::is_uppercase)
                && characters.all(|character| {
                    character.is_alphabetic()
                        || matches!(character, '.' | '\'' | '’' | '-' | '_' | ')')
                        || ('\u{0300}'..='\u{036f}').contains(&character)
                })
        })
}

fn is_pdf_filename_name_particle(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "de" | "del"
            | "della"
            | "di"
            | "da"
            | "das"
            | "dos"
            | "du"
            | "la"
            | "le"
            | "van"
            | "von"
            | "der"
            | "den"
            | "ter"
            | "bin"
            | "al"
            | "el"
            | "ben"
            | "af"
            | "ap"
            | "y"
    )
}

fn strip_pdf_filename_notes(mut title: String) -> String {
    loop {
        let trimmed = title.trim_end();
        let lowercase = trimmed.to_ascii_lowercase();
        if let Some(suffix) = [" - outgoing", " - incoming", " - final", " - draft"]
            .into_iter()
            .find(|suffix| lowercase.ends_with(suffix))
        {
            title = trimmed[..trimmed.len() - suffix.len()]
                .trim_end()
                .to_owned();
            continue;
        }
        if trimmed.ends_with(']') {
            let Some(open) = trimmed.rfind('[') else {
                return title;
            };
            let note = trimmed[open + 1..trimmed.len() - 1]
                .trim()
                .to_ascii_lowercase();
            if note
                .chars()
                .all(|character| character.is_ascii_digit() || character == '.')
                || note.starts_with("draft")
                || note == "show draft"
                || note.starts_with("set up at ")
                || note.starts_with("version ")
            {
                title = trimmed[..open].trim_end().to_owned();
                continue;
            }
        } else if trimmed.ends_with(')') {
            let Some(open) = trimmed.rfind('(') else {
                return title;
            };
            let note = trimmed[open + 1..trimmed.len() - 1]
                .trim()
                .to_ascii_lowercase();
            if note
                .chars()
                .all(|character| character.is_ascii_digit() || character == '.')
                || matches!(
                    note.as_str(),
                    "final" | "draft" | "final draft" | "working draft"
                )
                || note.starts_with("version ")
            {
                title = trimmed[..open].trim_end().to_owned();
                continue;
            }
        }
        return title;
    }
}

fn strip_pdf_filename_date_suffix(mut title: String) -> String {
    let Some(start) = title
        .char_indices()
        .rev()
        .find(|(_, character)| {
            character.is_whitespace() || matches!(character, '-' | '_' | '–' | '—')
        })
        .map(|(index, character)| index + character.len_utf8())
    else {
        return title;
    };
    let date = title[start..].trim();
    let parts = date.split('.').collect::<Vec<_>>();
    let is_dotted_date = match parts.as_slice() {
        [month, year] => {
            month
                .parse::<u32>()
                .is_ok_and(|month| (1..=12).contains(&month))
                && year.len() == 4
                && year.chars().all(|character| character.is_ascii_digit())
        }
        [month, day, year] => {
            month
                .parse::<u32>()
                .is_ok_and(|month| (1..=12).contains(&month))
                && day.parse::<u32>().is_ok_and(|day| (1..=31).contains(&day))
                && matches!(year.len(), 2 | 4)
                && year.chars().all(|character| character.is_ascii_digit())
        }
        _ => false,
    };
    let is_compact_date = date.len() == 6
        && date.chars().all(|character| character.is_ascii_digit())
        && date[2..4]
            .parse::<u32>()
            .is_ok_and(|month| (1..=12).contains(&month))
        && date[4..6]
            .parse::<u32>()
            .is_ok_and(|day| (1..=31).contains(&day));
    if is_dotted_date || is_compact_date {
        title.truncate(start);
        let trimmed_len = title
            .trim_end_matches(|character: char| {
                character.is_whitespace() || matches!(character, '-' | '_' | '–' | '—')
            })
            .len();
        title.truncate(trimmed_len);
    }
    title
}

fn strip_underscored_pdf_filename_author(title: &str) -> String {
    let parts = title.split('_').collect::<Vec<_>>();
    for split in 1..parts.len() {
        let author = parts[split..].join(" ");
        if author.chars().any(char::is_lowercase) && looks_like_pdf_filename_author(&author) {
            return parts[..split].join("_");
        }
    }
    title.to_owned()
}

fn strip_hyphenated_pdf_filename_author(title: &str) -> String {
    let parts = title.split('-').collect::<Vec<_>>();
    for split in 1..parts.len() {
        let candidate = parts[..split].join("-");
        let candidate_letters = candidate
            .chars()
            .filter(|character| character.is_alphabetic())
            .collect::<Vec<_>>();
        if candidate_letters.len() < 3
            || !candidate_letters
                .iter()
                .all(|character| character.is_uppercase())
        {
            continue;
        }
        let author = parts[split..].join(" ");
        if author.chars().any(char::is_lowercase) && looks_like_pdf_filename_author(&author) {
            return candidate;
        }
    }
    title.to_owned()
}

fn screenplay_title_matches_filename(imported: &str, filename_title: &str) -> bool {
    let normalize = |text: &str| {
        text.chars()
            .filter(|character| character.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect::<String>()
    };
    let expected = normalize(filename_title);
    let actual = normalize(imported);
    if expected.is_empty() || actual != expected {
        return false;
    }
    !imported.lines().any(|line| {
        let letters = line
            .chars()
            .filter(|character| character.is_alphabetic())
            .count();
        letters > 0 && letters <= 3
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ScreenplayJsonDraft {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    credit: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    draft_date: Option<String>,
    #[serde(default)]
    contact: Option<String>,
    #[serde(default)]
    include_title_page: Option<bool>,
    paragraphs: Vec<ScreenplayJsonParagraph>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ScreenplayJsonParagraph {
    kind: Element,
    text: String,
    #[serde(default)]
    style: Option<ScreenplayJsonStyle>,
    #[serde(default)]
    scene_number: Option<String>,
    #[serde(default)]
    synopsis: String,
    #[serde(default)]
    omitted: bool,
    #[serde(default)]
    dual: bool,
}

#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ScreenplayJsonStyle {
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ScreenplayScenePlan {
    schema_version: u8,
    scene_id: u64,
    synopsis: String,
    intention: String,
    obstacle: String,
    reaction: String,
    three_act: SceneThreeAct,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ScreenplayStoryPlan {
    schema_version: u8,
    story_embryo: StoryEmbryo,
}

impl From<ScreenplayJsonStyle> for TextStyle {
    fn from(style: ScreenplayJsonStyle) -> Self {
        Self {
            bold: style.bold,
            italic: style.italic,
            underline: style.underline,
            strikethrough: style.strikethrough,
            ..Self::default()
        }
    }
}

fn screenplay_json_schema() -> serde_json::Value {
    serde_json::json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "title": "Scrupulous screenplay draft",
        "description": "Input to `scrupulous-studio-cli screenplay write --format json`.",
        "type": "object",
        "additionalProperties": false,
        "required": ["paragraphs"],
        "properties": {
            "title": {"type": "string"},
            "author": {"type": "string"},
            "credit": {"type": "string"},
            "source": {"type": "string"},
            "draft_date": {"type": "string"},
            "contact": {"type": "string"},
            "include_title_page": {"type": "boolean"},
            "paragraphs": {
                "type": "array",
                "minItems": 1,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["kind", "text"],
                    "properties": {
                        "kind": {"type": "string", "enum": [
                            "SceneHeading", "Action", "Character", "Dialogue", "Parenthetical",
                            "Transition", "Shot", "General", "Centered", "Lyrics", "Section",
                            "Synopsis", "PageBreak"
                        ]},
                        "text": {"type": "string"},
                        "style": {
                            "type": "object",
                            "additionalProperties": false,
                            "properties": {
                                "bold": {"type": "boolean"},
                                "italic": {"type": "boolean"},
                                "underline": {"type": "boolean"},
                                "strikethrough": {"type": "boolean"}
                            }
                        },
                        "scene_number": {"type": ["string", "null"]},
                        "synopsis": {"type": "string"},
                        "omitted": {"type": "boolean"},
                        "dual": {"type": "boolean"}
                    }
                }
            }
        }
    })
}

fn screenplay_scene_plan_schema() -> serde_json::Value {
    serde_json::json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "title": "Scrupulous scene plan",
        "description": "Complete this plan before writing the scene's screenplay paragraphs. Then pass it to `screenplay apply-plan`.",
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version", "scene_id", "synopsis", "intention", "obstacle", "reaction", "three_act"],
        "properties": {
            "schema_version": {"const": 1},
            "scene_id": {"type": "integer", "minimum": 1},
            "synopsis": {"type": "string", "minLength": 1},
            "intention": {"type": "string", "minLength": 1, "description": "Concrete immediate objective the character pursues in this scene."},
            "obstacle": {"type": "string", "minLength": 1, "description": "Active resistance that blocks or complicates that objective."},
            "reaction": {"type": "string", "minLength": 1, "description": "Choice or action caused by the collision, and its consequence beyond this scene."},
            "three_act": {
                "type": "object",
                "additionalProperties": false,
                "required": ["act_one", "act_two", "act_three"],
                "properties": {
                    "act_one": {
                        "type": "object", "additionalProperties": false,
                        "required": ["entry", "first_move", "turn"],
                        "properties": {
                            "entry": {"type": "string", "minLength": 1, "description": "Playable opening state and pressure already present."},
                            "first_move": {"type": "string", "minLength": 1, "description": "First concrete tactic used to pursue the intention."},
                            "turn": {"type": "string", "minLength": 1, "description": "Event that makes the opening tactic insufficient and pushes the scene into escalation."}
                        }
                    },
                    "act_two": {
                        "type": "object", "additionalProperties": false,
                        "required": ["tactic", "complication", "turn"],
                        "properties": {
                            "tactic": {"type": "string", "minLength": 1, "description": "Changed tactic or response to the first turn."},
                            "complication": {"type": "string", "minLength": 1, "description": "Specific complication that raises cost, risk, or opposition."},
                            "turn": {"type": "string", "minLength": 1, "description": "Reversal or discovery that forces the climactic choice."}
                        }
                    },
                    "act_three": {
                        "type": "object", "additionalProperties": false,
                        "required": ["climax", "outcome", "exit_state"],
                        "properties": {
                            "climax": {"type": "string", "minLength": 1, "description": "Decisive action or confrontation that resolves the scene's immediate conflict."},
                            "outcome": {"type": "string", "minLength": 1, "description": "What is won, lost, or changed as a direct result."},
                            "exit_state": {"type": "string", "minLength": 1, "description": "New situation, image, or question that carries the story into the next beat."}
                        }
                    }
                }
            }
        }
    })
}

fn screenplay_story_plan_schema() -> serde_json::Value {
    serde_json::json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "title": "Scrupulous Story Embryo plan",
        "description": "Required story-level structure for the AI screenplay planning workflow. Complete all eight plot points before planning scenes.",
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version", "story_embryo"],
        "properties": {
            "schema_version": {"const": 1},
            "story_embryo": {
                "type": "object",
                "additionalProperties": false,
                "required": [
                    "zone_of_comfort", "want", "unfamiliar_situation", "adaptation",
                    "get_what_they_wanted", "heavy_price", "return_to_familiar_situation",
                    "having_changed"
                ],
                "properties": {
                    "zone_of_comfort": {"type": "string", "minLength": 1, "description": "1. Identify the protagonist and describe their familiar zone of comfort."},
                    "want": {"type": "string", "minLength": 1, "description": "2. What does the protagonist want? State a specific desire or goal."},
                    "unfamiliar_situation": {"type": "string", "minLength": 1, "description": "3. What unfamiliar situation takes the protagonist out of their comfort zone?"},
                    "adaptation": {"type": "string", "minLength": 1, "description": "4. How does the protagonist adapt to the unfamiliar situation?"},
                    "get_what_they_wanted": {"type": "string", "minLength": 1, "description": "5. How does the protagonist get what they wanted?"},
                    "heavy_price": {"type": "string", "minLength": 1, "description": "6. What heavy price or meaningful consequence do they pay for getting it?"},
                    "return_to_familiar_situation": {"type": "string", "minLength": 1, "description": "7. How do they return to their familiar situation, literally or thematically?"},
                    "having_changed": {"type": "string", "minLength": 1, "description": "8. How has the protagonist changed by the end?"}
                }
            }
        }
    })
}

fn screenplay_json_document(bytes: &[u8]) -> Result<Document, Box<dyn std::error::Error>> {
    let json_bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let draft: ScreenplayJsonDraft = serde_json::from_slice(json_bytes)?;
    if draft.paragraphs.is_empty() {
        return Err("A screenplay JSON draft must contain at least one paragraph".into());
    }
    if draft.paragraphs.len() > MAX_PARAGRAPHS {
        return Err(format!("A screenplay cannot exceed {MAX_PARAGRAPHS} paragraphs").into());
    }
    let metadata_present = [
        draft.title.as_deref(),
        draft.author.as_deref(),
        draft.credit.as_deref(),
        draft.source.as_deref(),
        draft.draft_date.as_deref(),
        draft.contact.as_deref(),
    ]
    .into_iter()
    .flatten()
    .any(|value| !value.trim().is_empty());

    let mut document = Document::default();
    document.paragraphs.clear();
    for (index, source) in draft.paragraphs.into_iter().enumerate() {
        let mut paragraph = Paragraph::new(index as u64 + 1, source.kind, source.text);
        if let Some(style) = source.style {
            paragraph.style = style.into();
        }
        paragraph.scene_number = source.scene_number;
        paragraph.synopsis = source.synopsis;
        paragraph.omitted = source.omitted;
        paragraph.dual = source.dual;
        document.paragraphs.push(paragraph);
    }
    document.next_id = document.paragraphs.len() as u64 + 1;

    if let Some(title) = draft.title {
        document.title_page.title = title;
    }
    if let Some(author) = draft.author {
        document.title_page.author = author;
    }
    if let Some(credit) = draft.credit {
        document.title_page.credit = credit;
    }
    if let Some(source) = draft.source {
        document.title_page.source = source;
    }
    if let Some(draft_date) = draft.draft_date {
        document.title_page.draft_date = draft_date;
    }
    if let Some(contact) = draft.contact {
        document.title_page.contact = contact;
    }
    document.include_title_page = draft.include_title_page.unwrap_or(metadata_present);
    document.rebuild_script_dictionary();
    document.validate()?;
    Ok(document)
}

fn read_screenplay_input(path: Option<&str>) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if let Some(path) = path.filter(|path| *path != "-") {
        return Ok(bounded_read(Path::new(path), MAX_FILE_BYTES)?);
    }
    let mut bytes = Vec::new();
    io::stdin()
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err("Screenplay input exceeds 16 MiB".into());
    }
    Ok(bytes)
}

fn screenplay_repair_preview(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() > 1 {
        return Err("Usage: screenplay repair-preview [INPUT|-]".into());
    }
    let bytes = read_screenplay_input(args.first().map(String::as_str))?;
    let source = std::str::from_utf8(&bytes)?;
    print_json(&scrupulous_switcher::screenplay_recovery::preview_source(
        source,
    ))
}

fn screenplay_source_document(
    bytes: &[u8],
    format: &str,
) -> Result<Document, Box<dyn std::error::Error>> {
    if bytes.is_empty() {
        return Err("Screenplay input is empty".into());
    }
    let content = std::str::from_utf8(bytes)?;
    let detected_format = if format == "auto" {
        let content = content.trim_start_matches('\u{feff}').trim_start();
        if scrupulous_switcher::scruple::looks_like(content) {
            "scruple"
        } else if content.starts_with('{') {
            "json"
        } else {
            "fountain"
        }
    } else {
        format
    };
    let mut document = match detected_format {
        "json" => screenplay_json_document(bytes)?,
        "fountain" | "fnt" => scrupulous_switcher::fountain::read(content)?,
        "scruple" | "scrupule" => scrupulous_switcher::scruple::read(content)?,
        _ => {
            return Err(format!(
                "Unsupported screenplay input format '{format}' (use auto, fountain, scruple, or json)"
            )
            .into());
        }
    };
    if document.kind != scrupulous_studio_doc::DocumentKind::Screenplay {
        return Err("Screenplay input did not produce a screenplay document".into());
    }
    document.rebuild_script_dictionary();
    document.validate()?;
    Ok(document)
}

fn screenplay_write(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let output = args
        .first()
        .ok_or("Usage: scrupulous-studio-cli screenplay write OUTPUT.scrupulous [INPUT|-] [--format auto|fountain|scruple|json]")?;
    if scrupulous_switcher::extension(Path::new(output)) != "scrupulous" {
        return Err("Screenplay output must use the .scrupulous extension".into());
    }
    let mut input = None;
    let mut format = "auto".to_owned();
    let mut index = 1;
    while index < args.len() {
        let argument = args[index].as_str();
        if argument == "--format" {
            format = args
                .get(index + 1)
                .ok_or("Missing value after --format")?
                .clone();
            index += 2;
        } else if let Some(value) = argument.strip_prefix("--format=") {
            format = value.to_owned();
            index += 1;
        } else if argument.starts_with('-') && argument != "-" {
            return Err(format!("Unknown screenplay write option '{argument}'").into());
        } else if input.replace(argument.to_owned()).is_some() {
            return Err("Screenplay write accepts at most one input file".into());
        } else {
            index += 1;
        }
    }
    if let Some(input) = input.as_deref().filter(|path| *path != "-") {
        let input_path = Path::new(input);
        let output_path = Path::new(output);
        if input_path
            .canonicalize()
            .ok()
            .is_some_and(|input| output_path.canonicalize().ok().as_ref() == Some(&input))
        {
            return Err("Screenplay input and output must be different files".into());
        }
    }

    let bytes = read_screenplay_input(input.as_deref())?;
    let document = screenplay_source_document(&bytes, &format)?;
    scrupulous_studio_engine::io::write(Path::new(output), &document)?;
    eprintln!(
        "Wrote {}: {} paragraphs, {} scenes, {} words",
        output,
        document.paragraphs.len(),
        document.scenes().len(),
        document.word_count()
    );
    Ok(())
}

fn screenplay_paragraph_json(paragraph: &Paragraph) -> serde_json::Value {
    serde_json::json!({
        "id": paragraph.id,
        "kind": paragraph.kind,
        "text": paragraph.text,
        "style": paragraph.style,
        "scene_number": paragraph.scene_number,
        "synopsis": paragraph.synopsis,
        "omitted": paragraph.omitted,
        "dual": paragraph.dual,
    })
}

fn read_screenplay(path: &Path) -> Result<Document, Box<dyn std::error::Error>> {
    let document = scrupulous_studio_engine::io::read(path)?;
    if document.kind != scrupulous_studio_doc::DocumentKind::Screenplay {
        return Err("Input is not a screenplay document".into());
    }
    Ok(document)
}

fn screenplay_outline_json(document: &Document) -> serde_json::Value {
    let scenes = document.scenes();
    screenplay_outline_page_json(document, &scenes, scenes.len())
}

fn screenplay_outline_page_json(
    document: &Document,
    scenes: &[Scene],
    scene_count: usize,
) -> serde_json::Value {
    serde_json::json!({
        "schema_version": 1,
        "title": document.title_page.title,
        "scene_count": scene_count,
        "word_count": document.word_count(),
        "story_embryo": document.story_embryo,
        "scenes": scenes.iter().map(|scene| serde_json::json!({
            "scene": scene,
            "mapping": document.scene_mappings.get(&scene.id),
        })).collect::<Vec<_>>(),
    })
}

fn screenplay_outline(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = args.first().ok_or(
        "Usage: scrupulous-studio-cli screenplay outline INPUT.scrupulous [--format json|text]",
    )?;
    let mut format = "json";
    let mut index = 1;
    while index < args.len() {
        let argument = args[index].as_str();
        if argument == "--format" {
            format = args.get(index + 1).ok_or("Missing value after --format")?;
            index += 2;
        } else if let Some(value) = argument.strip_prefix("--format=") {
            format = value;
            index += 1;
        } else {
            return Err(format!("Unknown screenplay outline option '{argument}'").into());
        }
    }
    let document = read_screenplay(Path::new(input))?;
    match format {
        "json" => print_json(&screenplay_outline_json(&document)),
        "text" | "txt" => {
            let scenes = document.scenes();
            let mut stdout = io::stdout().lock();
            for (index, scene) in scenes.iter().enumerate() {
                writeln!(stdout, "{}. [id {}] {}", index + 1, scene.id, scene.heading)?;
                if !scene.synopsis.trim().is_empty() {
                    writeln!(stdout, "   {}", scene.synopsis)?;
                }
                writeln!(
                    stdout,
                    "   {} words{}{}",
                    scene.word_count,
                    if scene.characters.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", scene.characters.join(", "))
                    },
                    if scene.omitted { " · omitted" } else { "" }
                )?;
            }
            if scenes.is_empty() {
                writeln!(stdout, "No scene headings.")?;
            }
            Ok(())
        }
        _ => Err("Unsupported screenplay outline format (use json or text)".into()),
    }
}

fn screenplay_scene_by_id(document: &Document, scene_id: u64) -> Result<Scene, String> {
    document
        .scenes()
        .into_iter()
        .find(|scene| scene.id == scene_id)
        .ok_or_else(|| format!("No scene with heading ID {scene_id}"))
}

fn screenplay_scene_json(document: &Document, scene: &Scene) -> serde_json::Value {
    screenplay_scene_page_json(
        document,
        scene,
        &document.paragraphs[scene.start..scene.end],
    )
}

fn screenplay_scene_page_json(
    document: &Document,
    scene: &Scene,
    paragraphs: &[Paragraph],
) -> serde_json::Value {
    serde_json::json!({
        "schema_version": 1,
        "scene": scene,
        "paragraphs": paragraphs.iter().map(screenplay_paragraph_json).collect::<Vec<_>>(),
        "mapping": document.scene_mappings.get(&scene.id),
    })
}

fn screenplay_scene(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = args.first().ok_or(
        "Usage: scrupulous-studio-cli screenplay scene INPUT.scrupulous SCENE_HEADING_ID [--format json|fountain|scruple]",
    )?;
    let scene_id = args
        .get(1)
        .ok_or("Missing scene heading ID")?
        .parse::<u64>()
        .map_err(|_| "Scene heading ID must be a positive integer")?;
    if scene_id == 0 {
        return Err("Scene heading ID must be a positive integer".into());
    }
    let mut format = "json";
    let mut index = 2;
    while index < args.len() {
        let argument = args[index].as_str();
        if argument == "--format" {
            format = args.get(index + 1).ok_or("Missing value after --format")?;
            index += 2;
        } else if let Some(value) = argument.strip_prefix("--format=") {
            format = value;
            index += 1;
        } else {
            return Err(format!("Unknown screenplay scene option '{argument}'").into());
        }
    }
    let document = read_screenplay(Path::new(input))?;
    let scene = screenplay_scene_by_id(&document, scene_id)?;
    match format {
        "json" => print_json(&screenplay_scene_json(&document, &scene)),
        "fountain" | "fnt" | "scruple" | "scrupule" => {
            let mut fragment = document;
            fragment.paragraphs = fragment.paragraphs[scene.start..scene.end].to_vec();
            fragment.include_title_page = false;
            let text = if matches!(format, "fountain" | "fnt") {
                scrupulous_switcher::fountain::write_fragment(&fragment)
            } else {
                scrupulous_switcher::scruple::write(&fragment)?
            };
            io::stdout().lock().write_all(text.as_bytes())?;
            Ok(())
        }
        _ => Err("Unsupported screenplay scene format (use json, fountain, or scruple)".into()),
    }
}

fn screenplay_append(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = args.first().ok_or(
        "Usage: scrupulous-studio-cli screenplay append INPUT.scrupulous OUTPUT.scrupulous [DRAFT|-] [--format auto|fountain|scruple|json]",
    )?;
    let output = args.get(1).ok_or(
        "Usage: scrupulous-studio-cli screenplay append INPUT.scrupulous OUTPUT.scrupulous [DRAFT|-] [--format auto|fountain|scruple|json]",
    )?;
    if scrupulous_switcher::extension(Path::new(output)) != "scrupulous" {
        return Err("Screenplay output must use the .scrupulous extension".into());
    }
    let mut source = None;
    let mut format = "auto".to_owned();
    let mut index = 2;
    while index < args.len() {
        let argument = args[index].as_str();
        if argument == "--format" {
            format = args
                .get(index + 1)
                .ok_or("Missing value after --format")?
                .clone();
            index += 2;
        } else if let Some(value) = argument.strip_prefix("--format=") {
            format = value.to_owned();
            index += 1;
        } else if argument.starts_with('-') && argument != "-" {
            return Err(format!("Unknown screenplay append option '{argument}'").into());
        } else if source.replace(argument.to_owned()).is_some() {
            return Err("Screenplay append accepts at most one draft input".into());
        } else {
            index += 1;
        }
    }
    if let Some(source_path) = source.as_deref().filter(|path| *path != "-") {
        if Path::new(source_path)
            .canonicalize()
            .ok()
            .is_some_and(|source| Path::new(output).canonicalize().ok().as_ref() == Some(&source))
        {
            return Err("Draft input and screenplay output must be different files".into());
        }
    }

    let mut document = scrupulous_studio_engine::io::read(Path::new(input))?;
    if document.kind != scrupulous_studio_doc::DocumentKind::Screenplay {
        return Err("Input is not a screenplay document".into());
    }
    if document.story_embryo.is_none() {
        return Err("This screenplay needs all eight Story Embryo plot points before AI scene drafting. Run `screenplay story-plan`, then `screenplay apply-story-plan`.".into());
    }
    let bytes = read_screenplay_input(source.as_deref())?;
    let draft = screenplay_source_document(&bytes, &format)?;
    if document.paragraphs.len() + draft.paragraphs.len() > MAX_PARAGRAPHS {
        return Err(format!("A screenplay cannot exceed {MAX_PARAGRAPHS} paragraphs").into());
    }
    let appended = draft.paragraphs.len();
    for mut paragraph in draft.paragraphs {
        paragraph.id = document.allocate_id()?;
        document.paragraphs.push(paragraph);
    }
    document.rebuild_script_dictionary();
    document.validate()?;
    scrupulous_studio_engine::io::write(Path::new(output), &document)?;
    eprintln!(
        "Appended {appended} paragraphs to {output}: {} scenes, {} words",
        document.scenes().len(),
        document.word_count()
    );
    Ok(())
}

fn screenplay_revision(args: &[String], write: bool) -> Result<(), Box<dyn std::error::Error>> {
    let expected = if write { 3 } else { 2 };
    if args.len() != expected {
        return Err("Usage: screenplay preview-revision INPUT PROPOSAL.json|- or screenplay apply-revision INPUT OUTPUT PROPOSAL.json|-".into());
    }
    let document = read_screenplay(Path::new(&args[0]))?;
    let proposal = read_screenplay_input(args.last().map(String::as_str))?;
    let revised = mcp::revision::apply(&document, serde_json::from_slice(&proposal)?)?;
    let changes = mcp::revision::summarize(&document, &revised);
    if document == revised {
        return Err("The proposal makes no changes to the screenplay.".into());
    }
    if write {
        let output = Path::new(&args[1]);
        if scrupulous_switcher::extension(output) != "scrupulous" {
            return Err("Screenplay output must use the .scrupulous extension".into());
        }
        scrupulous_studio_engine::io::write(output, &revised)?;
    }
    print_json(&serde_json::json!({"applied": write, "changes": changes}))
}

fn screenplay_story_plan(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = args
        .first()
        .ok_or("Usage: scrupulous-studio-cli screenplay story-plan INPUT.scrupulous")?;
    if args.len() != 1 {
        return Err("Usage: scrupulous-studio-cli screenplay story-plan INPUT.scrupulous".into());
    }
    let document = read_screenplay(Path::new(input))?;
    print_json(&screenplay_story_plan_json(&document))
}

fn screenplay_story_plan_json(document: &Document) -> serde_json::Value {
    let scenes = document.index_cards();
    serde_json::json!({
        "instruction": "Complete the eight Story Embryo plot points for this whole story before drafting or planning individual scenes. Return only one JSON object matching response_schema. Fill every field with a specific, causal answer; make the protagonist, desire, unfamiliar situation, adaptation, success, cost, return, and change connect. The return may be literal or thematic. Use the supplied screenplay context, preserve established facts, and do not write screenplay prose.",
        "story_title": document.title_page.title,
        "existing_story_embryo": document.story_embryo,
        "outline": scenes.iter().map(|scene| serde_json::json!({
            "id": scene.id,
            "number": scene.number,
            "heading": scene.heading,
            "synopsis": scene.synopsis,
            "characters": scene.characters,
            "word_count": scene.word_count,
            "omitted": scene.omitted,
            "mapping": document.scene_mappings.get(&scene.id),
        })).collect::<Vec<_>>(),
        "response_template": {
            "schema_version": 1,
            "story_embryo": {
                "zone_of_comfort": "",
                "want": "",
                "unfamiliar_situation": "",
                "adaptation": "",
                "get_what_they_wanted": "",
                "heavy_price": "",
                "return_to_familiar_situation": "",
                "having_changed": ""
            }
        },
        "response_schema": screenplay_story_plan_schema(),
    })
}

fn screenplay_apply_story_plan(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() != 3 {
        return Err("Usage: scrupulous-studio-cli screenplay apply-story-plan INPUT.scrupulous OUTPUT.scrupulous PLAN.json|-".into());
    }
    let input_path = Path::new(&args[0]);
    let output_path = Path::new(&args[1]);
    if scrupulous_switcher::extension(output_path) != "scrupulous" {
        return Err("Screenplay output must use the .scrupulous extension".into());
    }
    let plan_bytes = read_screenplay_input(Some(&args[2]))?;
    let plan: ScreenplayStoryPlan = serde_json::from_slice(&plan_bytes)?;
    let mut document = read_screenplay(input_path)?;
    apply_screenplay_story_plan(&mut document, plan)?;
    scrupulous_studio_engine::io::write(output_path, &document)?;
    eprintln!("Applied complete Story Embryo to {}", output_path.display());
    Ok(())
}

fn apply_screenplay_story_plan(
    document: &mut Document,
    plan: ScreenplayStoryPlan,
) -> Result<(), Box<dyn std::error::Error>> {
    if plan.schema_version != 1 {
        return Err(format!(
            "Unsupported Story Embryo plan schema version {}",
            plan.schema_version
        )
        .into());
    }
    let empty_points = plan
        .story_embryo
        .plot_points()
        .iter()
        .filter_map(|(field, value)| value.trim().is_empty().then_some(*field))
        .collect::<Vec<_>>();
    if !empty_points.is_empty() {
        return Err(format!(
            "Story Embryo is missing answers for: {}",
            empty_points.join(", ")
        )
        .into());
    }
    document.story_embryo = Some(plan.story_embryo);
    document.validate()?;
    Ok(())
}

fn screenplay_plan(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = args
        .first()
        .ok_or("Usage: scrupulous-studio-cli screenplay plan INPUT.scrupulous SCENE_HEADING_ID")?;
    let scene_id = args
        .get(1)
        .ok_or("Missing scene heading ID")?
        .parse::<u64>()
        .map_err(|_| "Scene heading ID must be a positive integer")?;
    if args.len() != 2 || scene_id == 0 {
        return Err(
            "Usage: scrupulous-studio-cli screenplay plan INPUT.scrupulous SCENE_HEADING_ID".into(),
        );
    }
    let document = read_screenplay(Path::new(input))?;
    print_json(&screenplay_plan_json(&document, scene_id)?)
}

fn screenplay_plan_json(document: &Document, scene_id: u64) -> Result<serde_json::Value, String> {
    if document.story_embryo.is_none() {
        return Err("This screenplay needs all eight Story Embryo plot points before scene planning. Run `screenplay story-plan`, then `screenplay apply-story-plan`.".into());
    }
    let scenes = document.index_cards();
    let scene_index = scenes
        .iter()
        .position(|scene| scene.id == scene_id)
        .ok_or_else(|| format!("No scene heading with ID {scene_id}"))?;
    let scene = &scenes[scene_index];
    let scene_paragraphs = document
        .paragraphs
        .get(scene.start..scene.end)
        .ok_or("Scene paragraph range is invalid")?;
    let prior_scene = scene_index
        .checked_sub(1)
        .and_then(|index| scenes.get(index));
    let next_scene = scenes.get(scene_index + 1);
    let scene_notes = document
        .notes
        .iter()
        .filter(|note| {
            document
                .index(note.paragraph)
                .is_some_and(|index| (scene.start..scene.end).contains(&index))
        })
        .collect::<Vec<_>>();
    let scene_beats = document
        .beats
        .iter()
        .filter(|beat| beat.scene == Some(scene_id))
        .collect::<Vec<_>>();
    let existing_mapping = document
        .scene_mappings
        .get(&scene_id)
        .cloned()
        .unwrap_or_default();

    Ok(serde_json::json!({
        "instruction": "Plan this scene before drafting any screenplay paragraphs. Return only one JSON object matching response_schema; replace every empty string in response_template with a specific answer. Keep answers causal and concrete: playable actions, specific opposition, escalating costs, a decisive climax, and a changed exit state. Keep this scene consistent with the required story-level Story Embryo supplied below; the scene should advance relevant plot points without forcing the entire eight-point journey into one scene. Do not invent facts that contradict the supplied context. Do not write dialogue or action paragraphs yet.",
        "story_title": document.title_page.title,
        "story_embryo": document.story_embryo,
        "scene": {
            "id": scene.id,
            "number": scene.number,
            "heading": scene.heading,
            "synopsis": scene.synopsis,
            "characters": scene.characters,
            "word_count": scene.word_count,
            "current_paragraphs": scene_paragraphs.iter().map(screenplay_paragraph_json).collect::<Vec<_>>(),
            "notes": scene_notes,
            "linked_beats": scene_beats,
            "mapping": existing_mapping,
            "production": document.production.get(&scene_id),
        },
        "neighboring_scenes": {
            "previous": prior_scene.map(|scene| serde_json::json!({
                "id": scene.id, "heading": scene.heading, "synopsis": scene.synopsis,
                "characters": scene.characters, "omitted": scene.omitted
            })),
            "next": next_scene.map(|scene| serde_json::json!({
                "id": scene.id, "heading": scene.heading, "synopsis": scene.synopsis,
                "characters": scene.characters, "omitted": scene.omitted
            })),
        },
        "planning_questions": [
            "What immediate, playable intention brings the character into this scene, and what active obstacle blocks it?",
            "What choice or reaction follows the collision, and how does it change the story beyond this scene?",
            "Act I: What state and pressure are present on entry, what is the first move, and what turn makes that move insufficient?",
            "Act II: What tactic changes, what specific complication raises the cost, and what reversal forces a climactic choice?",
            "Act III: What decisive action resolves the immediate conflict, what is the direct outcome, and what changed state carries us out?",
        ],
        "response_template": {
            "schema_version": 1,
            "scene_id": scene_id,
            "synopsis": "",
            "intention": "",
            "obstacle": "",
            "reaction": "",
            "three_act": {
                "act_one": {"entry": "", "first_move": "", "turn": ""},
                "act_two": {"tactic": "", "complication": "", "turn": ""},
                "act_three": {"climax": "", "outcome": "", "exit_state": ""}
            }
        },
        "response_schema": screenplay_scene_plan_schema(),
    }))
}

fn screenplay_apply_plan(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() != 3 {
        return Err("Usage: scrupulous-studio-cli screenplay apply-plan INPUT.scrupulous OUTPUT.scrupulous PLAN.json|-".into());
    }
    let input_path = Path::new(&args[0]);
    let output_path = Path::new(&args[1]);
    if scrupulous_switcher::extension(output_path) != "scrupulous" {
        return Err("Screenplay output must use the .scrupulous extension".into());
    }
    let plan_bytes = read_screenplay_input(Some(&args[2]))?;
    let plan: ScreenplayScenePlan = serde_json::from_slice(&plan_bytes)?;
    let scene_id = plan.scene_id;
    let mut document = read_screenplay(input_path)?;
    apply_screenplay_scene_plan(&mut document, plan)?;
    scrupulous_studio_engine::io::write(output_path, &document)?;
    eprintln!(
        "Applied scene plan to heading ID {scene_id} in {}",
        output_path.display()
    );
    Ok(())
}

fn apply_screenplay_scene_plan(
    document: &mut Document,
    plan: ScreenplayScenePlan,
) -> Result<(), Box<dyn std::error::Error>> {
    if plan.schema_version != 1 {
        return Err(format!(
            "Unsupported scene plan schema version {}",
            plan.schema_version
        )
        .into());
    }
    if document.story_embryo.is_none() {
        return Err("This screenplay needs all eight Story Embryo plot points before applying scene plans. Run `screenplay story-plan`, then `screenplay apply-story-plan`.".into());
    }
    let heading = document
        .paragraph(plan.scene_id)
        .filter(|paragraph| paragraph.kind == Element::SceneHeading)
        .ok_or_else(|| format!("Scene heading ID {} was not found", plan.scene_id))?;
    let heading_index = document
        .index(heading.id)
        .ok_or("Scene heading is missing from the document")?;
    let mut empty_fields = Vec::new();
    if plan.synopsis.trim().is_empty() {
        empty_fields.push("synopsis");
    }
    if plan.intention.trim().is_empty() {
        empty_fields.push("intention");
    }
    if plan.obstacle.trim().is_empty() {
        empty_fields.push("obstacle");
    }
    if plan.reaction.trim().is_empty() {
        empty_fields.push("reaction");
    }
    let act_fields = [
        ("three_act.act_one.entry", &plan.three_act.act_one.entry),
        (
            "three_act.act_one.first_move",
            &plan.three_act.act_one.first_move,
        ),
        ("three_act.act_one.turn", &plan.three_act.act_one.turn),
        ("three_act.act_two.tactic", &plan.three_act.act_two.tactic),
        (
            "three_act.act_two.complication",
            &plan.three_act.act_two.complication,
        ),
        ("three_act.act_two.turn", &plan.three_act.act_two.turn),
        (
            "three_act.act_three.climax",
            &plan.three_act.act_three.climax,
        ),
        (
            "three_act.act_three.outcome",
            &plan.three_act.act_three.outcome,
        ),
        (
            "three_act.act_three.exit_state",
            &plan.three_act.act_three.exit_state,
        ),
    ];
    empty_fields.extend(
        act_fields
            .iter()
            .filter_map(|(field, value)| value.trim().is_empty().then_some(*field)),
    );
    if !empty_fields.is_empty() {
        return Err(format!(
            "Scene plan is missing answers for: {}",
            empty_fields.join(", ")
        )
        .into());
    }

    let mapping = document
        .scene_mappings
        .get(&plan.scene_id)
        .cloned()
        .unwrap_or_default();
    let mut mapping = mapping;
    mapping.intention = plan.intention;
    mapping.obstacle = plan.obstacle;
    mapping.reaction = plan.reaction;
    mapping.three_act = plan.three_act;
    document.paragraphs[heading_index].synopsis = plan.synopsis;
    document.scene_mappings.insert(plan.scene_id, mapping);
    document.validate()?;
    Ok(())
}

fn screenplay_inspect(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = args.first().ok_or(
        "Usage: scrupulous-studio-cli screenplay inspect INPUT.scrupulous [--format json|fountain|scruple]",
    )?;
    let mut format = "json";
    let mut index = 1;
    while index < args.len() {
        let argument = args[index].as_str();
        if argument == "--format" {
            format = args.get(index + 1).ok_or("Missing value after --format")?;
            index += 2;
        } else if let Some(value) = argument.strip_prefix("--format=") {
            format = value;
            index += 1;
        } else {
            return Err(format!("Unknown screenplay inspect option '{argument}'").into());
        }
    }
    let document = scrupulous_studio_engine::io::read(Path::new(input))?;
    if document.kind != scrupulous_studio_doc::DocumentKind::Screenplay {
        return Err("Input is not a screenplay document".into());
    }
    match format {
        "json" => print_json(&serde_json::json!({
            "schema_version": 1,
            "title": document.title_page,
            "include_title_page": document.include_title_page,
            "paragraph_count": document.paragraphs.len(),
            "word_count": document.word_count(),
            "story_embryo": document.story_embryo,
            "paragraphs": document.paragraphs.iter().map(screenplay_paragraph_json).collect::<Vec<_>>(),
            "scenes": document.scenes(),
            "characters": document.characters(),
            "scene_mappings": document.scene_mappings,
        })),
        "fountain" => {
            let export = scrupulous_switcher::fountain::write_with_report(&document);
            for loss in export.losses {
                eprintln!("Fountain export warning: {loss}");
            }
            io::stdout().lock().write_all(export.text.as_bytes())?;
            Ok(())
        }
        "scruple" | "scrupule" => {
            let text = scrupulous_switcher::scruple::write(&document)?;
            io::stdout().lock().write_all(text.as_bytes())?;
            Ok(())
        }
        _ => {
            Err("Unsupported screenplay inspection format (use json, fountain, or scruple)".into())
        }
    }
}

fn export_animated_player(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = Path::new(arg(args, 0)?);
    let output = Path::new(arg(args, 1)?);
    let mut options = scrupulous_switcher::animated_js::ExportOptions::default();
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--wpm" => {
                index += 1;
                options.default_wpm = arg(args, index)?.parse()?;
            }
            "--base-pause" => {
                index += 1;
                options.base_pause = arg(args, index)?.parse()?;
            }
            "--theme" => {
                index += 1;
                options.theme = match arg(args, index)?.to_ascii_lowercase().as_str() {
                    "auto" => scrupulous_switcher::animated_js::Theme::Auto,
                    "light" => scrupulous_switcher::animated_js::Theme::Light,
                    "dark" => scrupulous_switcher::animated_js::Theme::Dark,
                    value => {
                        return Err(format!(
                            "Unknown animated player theme '{value}' (use auto, light, or dark)"
                        )
                        .into());
                    }
                };
            }
            "--lang" => {
                index += 1;
                options.language = Some(arg(args, index)?.to_owned());
            }
            "--srt" => options.include_srt = true,
            flag => return Err(format!("Unknown export-animated option '{flag}'").into()),
        }
        index += 1;
    }
    let document = scrupulous_studio_engine::io::read(input)?;
    let warnings = scrupulous_switcher::animated_js::export_animated(&document, &options, output)?;
    for warning in warnings {
        eprintln!("Animated export warning: {warning}");
    }
    println!(
        "Animated screenplay player exported to {}",
        output.display()
    );
    Ok(())
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str).unwrap_or("--help") {
        "--help" | "-h" | "help" => println!("{HELP}"),
        "--version" => println!("Scrupulous {}", env!("CARGO_PKG_VERSION")),
        "mcp" => mcp::run(&a[1..])?,
        "screenplay" => match a.get(1).map(String::as_str).unwrap_or("help") {
            "help" | "--help" | "-h" => println!(
                "{SCREENPLAY_HELP}\n  scrupulous-studio-cli screenplay repair-preview [INPUT|-]\n"
            ),
            command @ ("metadata" | "paragraphs" | "dialogue" | "notes" | "beats"
            | "production" | "schedule" | "pages") => mcp::context_cli(command, &a[2..])?,
            "schema" => print_json(&screenplay_json_schema())?,
            "write" => screenplay_write(&a[2..])?,
            "repair-preview" => screenplay_repair_preview(&a[2..])?,
            "analyze" => story_analysis::cli(&a[2..])?,
            "search" => story_analysis::search_cli(&a[2..])?,
            "compare" => story_analysis::compare_cli(&a[2..])?,
            "revision-schema" => print_json(&mcp::revision::proposal_schema())?,
            "preview-revision" => screenplay_revision(&a[2..], false)?,
            "apply-revision" => screenplay_revision(&a[2..], true)?,
            "append" => screenplay_append(&a[2..])?,
            "story-plan" => screenplay_story_plan(&a[2..])?,
            "story-plan-schema" => print_json(&screenplay_story_plan_schema())?,
            "apply-story-plan" => screenplay_apply_story_plan(&a[2..])?,
            "inspect" => screenplay_inspect(&a[2..])?,
            "outline" => screenplay_outline(&a[2..])?,
            "scene" => screenplay_scene(&a[2..])?,
            "plan-schema" => print_json(&screenplay_scene_plan_schema())?,
            "plan" => screenplay_plan(&a[2..])?,
            "apply-plan" => screenplay_apply_plan(&a[2..])?,
            command => {
                return Err(
                    format!("Unknown screenplay command '{command}'\n{SCREENPLAY_HELP}").into(),
                );
            }
        },
        "sample" | "new" => {
            let d = if a.first().is_some_and(|s| s == "sample") {
                scrupulous_studio_engine::sample::document()?
            } else {
                Session::blank().document
            };
            scrupulous_studio_engine::io::write(Path::new(arg(&a, 1)?), &d)?;
        }
        "project-sample" | "workspace-sample" => {
            let mut d = scrupulous_studio_engine::sample::document()?;
            d.schedule = d
                .scenes()
                .into_iter()
                .map(|s| scrupulous_studio_doc::ScheduleEntry::Scene {
                    scene: s.id,
                    day: 1,
                    minutes: 30,
                })
                .collect();
            let l = scrupulous_studio_doc::Library::from_document(d);
            scrupulous_studio_engine::library::save(Path::new(arg(&a, 1)?), &l)?;
        }
        "project-inspect" | "workspace-inspect" => print_json(
            &scrupulous_studio_engine::library::open(Path::new(arg(&a, 1)?))?,
        )?,
        "schedule" | "breakdown" => {
            let d = scrupulous_studio_engine::io::read(Path::new(arg(&a, 1)?))?;
            let text = if a.first().is_some_and(|s| s == "schedule") {
                scrupulous_studio_engine::production::schedule_csv(&d)
            } else {
                scrupulous_studio_engine::production::breakdown_csv(&d)
            };
            scrupulous_studio_engine::io::atomic_write(Path::new(arg(&a, 2)?), text.as_bytes())?;
        }
        "convert" => convert(&a[1..])?,
        "pdf-to-fountain" => pdf_to_fountain_batch(&a[1..])?,
        "export-animated" => export_animated_player(&a[1..])?,
        "diagnose-imports" => diagnose_imports(&a[1..])?,
        "import-debug" => import_debug::run(&a[1..])?,
        "pdf-import-debugging" | "pdf_import_debugging"
            if a.get(1)
                .is_some_and(|argument| argument == "extract-images") =>
        {
            pdf_import_debugging_extract_images(&a[2..])?
        }
        "pdf-import-debugging" | "pdf_import_debugging"
            if a.get(1).is_some_and(|argument| argument == "analyze") =>
        {
            pdf_import_debugging_analyze(&a[2..])?
        }
        "pdf-import-debugging" | "pdf_import_debugging"
            if a.get(1).is_some_and(|argument| argument == "compare") =>
        {
            pdf_import_debugging_compare(&a[2..])?
        }
        "pdf-debug" | "pdf-import-debugging" | "pdf_import_debugging" => {
            let input = Path::new(arg(&a, 1)?);
            let output = Path::new(arg(&a, 2)?);
            if input
                .canonicalize()
                .is_ok_and(|path| output.canonicalize().ok().as_ref() == Some(&path))
            {
                return Err("PDF debug output must differ from the source PDF".into());
            }
            let bytes = bounded_read(input, scrupulous_switcher::MAX_PDF_IMPORT_BYTES)?;
            let focused_pages = a[3..].iter().any(|argument| argument == "--focused-pages");
            let page_arguments = a[3..]
                .iter()
                .filter(|argument| argument.as_str() != "--focused-pages")
                .cloned()
                .collect::<Vec<_>>();
            if focused_pages && page_arguments.is_empty() {
                return Err("--focused-pages requires --page or --pages".into());
            }
            let page_selection = if !page_arguments.is_empty() {
                let source_page_count = scrupulous_switcher::pdf_import::page_count(&bytes)
                    .ok_or("Could not read the PDF page count needed to validate page selection")?;
                let selected_pages = parse_pdf_page_selection(&page_arguments, source_page_count)?
                    .ok_or("Specify at least one page with --page or --pages")?;
                Some((source_page_count, selected_pages))
            } else {
                None
            };
            let mut capture = scrupulous_switcher::pdf_debug::PdfDebugCapture::default();
            let filename = input.file_name().unwrap_or_default().to_string_lossy();
            let mut current_page_number = 0usize;
            let mut focused_capture_stopped = false;
            let last_selected_page = page_selection
                .as_ref()
                .and_then(|(_, selected_pages)| selected_pages.last().copied());
            let imported = scrupulous_switcher::decode_pdf_with_updates(&bytes, |event| {
                if let scrupulous_switcher::pdf_import::PdfImportEvent::PageStarted {
                    index, ..
                } = &event
                {
                    current_page_number = index + 1;
                }
                capture.observe(&event);
                if focused_pages
                    && matches!(
                        &event,
                        scrupulous_switcher::pdf_import::PdfImportEvent::PageFinished
                    )
                    && last_selected_page.is_some_and(|last| current_page_number >= last)
                {
                    focused_capture_stopped = true;
                    false
                } else {
                    true
                }
            });
            if focused_capture_stopped {
                let (source_page_count, selected_pages) = page_selection
                    .as_ref()
                    .ok_or("Focused capture requires page selection")?;
                let message = format!(
                    "Focused page diagnostic capture stopped after page {current_page_number}; full screenplay import and classification were not completed."
                );
                let bundle = scrupulous_switcher::pdf_debug::write_failure_bundle_for_pages(
                    &filename,
                    &bytes,
                    &capture.pages,
                    &message,
                    *source_page_count,
                    selected_pages,
                )?;
                scrupulous_studio_engine::io::atomic_write(output, &bundle)?;
                eprintln!(
                    "Focused page evidence saved to {} (full screenplay import was intentionally stopped after page {}).",
                    output.display(),
                    current_page_number
                );
                return Ok(());
            }
            let document = match imported {
                Ok(document) => document,
                Err(import_error) => {
                    let bundle = if let Some((source_page_count, selected_pages)) = &page_selection {
                        scrupulous_switcher::pdf_debug::write_failure_bundle_for_pages(
                            &filename,
                            &bytes,
                            &capture.pages,
                            &import_error.to_string(),
                            *source_page_count,
                            selected_pages,
                        )
                    } else {
                        scrupulous_switcher::pdf_debug::write_failure_bundle(
                            &filename,
                            &bytes,
                            &capture.pages,
                            &import_error.to_string(),
                        )
                    }
                        .map_err(|save_error| {
                            format!(
                                "PDF import failed: {import_error}; partial debug bundle could not be prepared: {save_error}"
                            )
                        })?;
                    scrupulous_studio_engine::io::atomic_write(output, &bundle).map_err(|save_error| {
                        format!(
                            "PDF import failed: {import_error}; partial debug bundle could not be saved to {}: {save_error}",
                            output.display()
                        )
                    })?;
                    return Err(format!(
                        "PDF import failed: {import_error}; partial debug bundle saved to {}",
                        output.display()
                    )
                    .into());
                }
            };
            let bundle = if let Some((source_page_count, selected_pages)) = &page_selection {
                scrupulous_switcher::pdf_debug::write_bundle_for_pages(
                    &filename,
                    &bytes,
                    &document,
                    &capture.pages,
                    *source_page_count,
                    selected_pages,
                )?
            } else {
                scrupulous_switcher::pdf_debug::write_bundle(
                    &filename,
                    &bytes,
                    &document,
                    &capture.pages,
                )?
            };
            scrupulous_studio_engine::io::atomic_write(output, &bundle)?;
        }
        "inspect" => {
            let d = scrupulous_studio_engine::io::read(Path::new(arg(&a, 1)?))?;
            let l = scrupulous_studio_layout::paginate(&d);
            print_json(
                &serde_json::json!({"title":d.title_page,"pages":l.pages.len(),"words":d.word_count(),"scenes":d.scenes(),"characters":d.characters(),"notes":d.notes,"beats":d.beats,"revisions":d.revisions,"production":d.production,"tags":d.tags,"schedule":d.schedule,"versions":d.versions.iter().map(|v|serde_json::json!({"id":v.id,"name":v.name})).collect::<Vec<_>>()}),
            )?;
        }
        "text" => {
            let d = scrupulous_studio_engine::io::read(Path::new(arg(&a, 1)?))?;
            let export = scrupulous_switcher::fountain::write_with_report(&d);
            for loss in export.losses {
                eprintln!("Fountain export warning: {loss}");
            }
            io::stdout().write_all(export.text.as_bytes())?;
        }
        "layout" => {
            let d = scrupulous_studio_engine::io::read(Path::new(arg(&a, 1)?))?;
            print_json(&scrupulous_studio_layout::paginate(&d))?;
        }
        "validate" => {
            let d = scrupulous_studio_engine::io::read(Path::new(arg(&a, 1)?))?;
            d.validate()?;
            println!(
                "Valid screenplay: {} elements, {} words",
                d.paragraphs.len(),
                d.word_count()
            );
        }
        "commands" => print_json(&scrupulous_studio_engine::command_catalog())?,
        "run" => {
            let mut session =
                Session::new(scrupulous_studio_engine::io::read(Path::new(arg(&a, 1)?))?)?;
            let source = arg(&a, 3)?;
            let mut bytes = Vec::new();
            if source == "-" {
                io::stdin()
                    .take(MAX_FILE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)?;
            } else {
                std::fs::File::open(source)?
                    .take(MAX_FILE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)?;
            }
            if bytes.len() > MAX_FILE_BYTES {
                return Err("Command file exceeds 16 MiB".into());
            }
            let text = std::str::from_utf8(&bytes)?;
            for (n, line) in text.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                let c: Command = serde_json::from_str(line)
                    .map_err(|e| format!("Command line {}: {e}", n + 1))?;
                session
                    .execute(c)
                    .map_err(|e| format!("Command line {}: {e}", n + 1))?;
            }
            scrupulous_studio_engine::io::write(Path::new(arg(&a, 2)?), &session.document)?;
        }
        other => return Err(format!("Unknown command: {other}\n{HELP}").into()),
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        if e.downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
        {
            return;
        }
        eprintln!("Scrupulous: {e}");
        std::process::exit(1);
    }
}
