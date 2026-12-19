mod browser;
mod compare;
mod context;
mod create;
mod library;
mod prompts;
mod review;
const REVIEW: &str = "screenplay_review_revision";
const DIFF: &str = "screenplay_diff";
const EXPORT: &str = "screenplay_export";
pub(crate) mod revision;
mod search;

use std::{collections::BTreeSet, net::Ipv4Addr, ops::Range, path::Path, sync::Arc};

use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock,
        GetPromptRequestParams, GetPromptResponse, Implementation, ListPromptsResult,
        ListResourcesResult, ListToolsResult, PaginatedRequestParams, ReadResourceRequestParams,
        ReadResourceResponse, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::RequestContext,
    transport::{
        stdio_pipes,
        streamable_http_server::{
            StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
        },
    },
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::{
    screenplay_outline_page_json, screenplay_plan_json, screenplay_scene_by_id,
    screenplay_scene_page_json, screenplay_story_plan_json,
};
use library::Library;

const HELP: &str = "Scrupulous MCP server\n\nUsage:\n  \
scrupulous-studio-cli mcp stdio INPUT.scrupulous [--revision-dir DIRECTORY]\n  \
scrupulous-studio-cli mcp http INPUT.scrupulous [--revision-dir DIRECTORY] [--port PORT]\n  \
scrupulous-studio-cli mcp tools INPUT.scrupulous [--revision-dir DIRECTORY]\n  \
scrupulous-studio-cli mcp call TOOL ARGUMENTS.json|- INPUT.scrupulous [--revision-dir DIRECTORY]\n\n\
INPUT can also be Fountain (.fountain), Scruple (.scrupule), or Final Draft (.fdx).\n\
Replace INPUT.scrupulous with --library MANIFEST.json to share multiple saved screenplays, or --empty with --revision-dir to start a new draft.\n\
Tools prints the MCP tool schemas; call invokes the same tools locally with JSON arguments.\n\
Provide --revision-dir to enable saving reviewed copies to an existing directory.\n\
HTTP listens on 127.0.0.1:8787/mcp by default. See docs/mcp.md for configuration.";
const LIST: &str = "screenplay_list";
const BROWSE: &str = "screenplay_browse";
const COMPARE: &str = "screenplay_compare";
const ANALYZE: &str = "screenplay_analyze";
const CREATE_PREVIEW: &str = "screenplay_preview_create";
const CREATE_SAVE: &str = "screenplay_save_create";
const SCHEMAS: &str = "screenplay_authoring_schema";
const OUTLINE: &str = "screenplay_outline";
const SCENE: &str = "screenplay_scene";
const FIND: &str = "screenplay_search";
const STORY_PLAN: &str = "screenplay_story_plan";
const SCENE_PLAN: &str = "screenplay_scene_plan";
const PREVIEW: &str = "screenplay_preview_revision";
const SAVE: &str = "screenplay_save_revision";
const SEARCH: &str = "search";
const FETCH: &str = "fetch";
const MAX_PAGE_SIZE: usize = 100;
const MAX_RESPONSE_BYTES: usize = 200 * 1024;

pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let Some((mode, args)) = args.split_first() else {
        println!("{HELP}");
        return Ok(());
    };
    if matches!(mode.as_str(), "help" | "--help" | "-h")
        || matches!(args, [arg] if arg == "--help" || arg == "-h")
    {
        println!("{HELP}");
        return Ok(());
    }
    let (invocation, args) = if mode == "call" {
        let [tool, arguments, rest @ ..] = args else {
            return Err(HELP.into());
        };
        (Some((tool.as_str(), arguments.as_str())), rest)
    } else {
        (None, args)
    };
    let mut port = match mode.as_str() {
        "http" => Some(8787),
        "stdio" | "tools" | "call" => None,
        _ => return Err(HELP.into()),
    };
    let (input, manifest, flags) = match args {
        [flag, flags @ ..] if flag == "--empty" => ("", false, flags),
        [flag, path, flags @ ..] if flag == "--library" => (path.as_str(), true, flags),
        [path, flags @ ..] if !path.starts_with('-') => (path.as_str(), false, flags),
        _ => return Err(HELP.into()),
    };
    let mut revision_dir = None;
    let mut explicit_port = false;
    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        let value = flags
            .next()
            .ok_or_else(|| format!("Missing value after {flag}"))?;
        match flag.as_str() {
            "--port" if port.is_some() && !explicit_port => {
                port = Some(value.parse::<u16>().map_err(|_| "Invalid MCP HTTP port")?);
                explicit_port = true;
            }
            "--revision-dir" if revision_dir.is_none() => revision_dir = Some(Path::new(value)),
            _ => return Err(format!("Invalid or duplicate MCP option {flag}\n{HELP}").into()),
        }
    }
    let library = if input.is_empty() {
        if revision_dir.is_none() {
            return Err("--empty requires --revision-dir.".into());
        }
        Library::empty(revision_dir)?
    } else {
        Library::open(Path::new(input), manifest, revision_dir)?
    };
    if mode == "tools" {
        return crate::print_json(&json!({"tools": tools(&library)}));
    }
    if let Some((name, arguments)) = invocation {
        let args = read_arguments(Some(arguments))?;
        return crate::print_json(&call_available(&library, name, args)?);
    }
    let server = ScreenplayServer {
        library: Arc::new(library),
        workers: Arc::new(Semaphore::new(4)),
    };
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async {
            if let Some(port) = port {
                serve_http(server, port).await?;
            } else {
                server.serve(stdio_pipes()).await?.waiting().await?;
            }
            Ok(())
        })
}

async fn serve_http(server: ScreenplayServer, port: u16) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts(["127.0.0.1", "localhost"])
        .enforce_origin_validation()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(256 * 1024);
    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(NeverSessionManager::default()),
        config,
    );
    eprintln!(
        "Scrupulous MCP listening at http://{}/mcp",
        listener.local_addr()?
    );
    axum::serve(listener, axum::Router::new().route_service("/mcp", service)).await
}

#[derive(Clone)]
struct ScreenplayServer {
    library: Arc<Library>,
    workers: Arc<Semaphore>,
}

impl ServerHandler for ScreenplayServer {
    fn get_info(&self) -> ServerConfig {
        let mut capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .enable_prompts()
            .build();
        capabilities.extensions = Some(std::collections::BTreeMap::from([(
            "io.modelcontextprotocol/ui".into(),
            Map::from_iter([("mimeTypes".into(), json!([browser::MIME_TYPE]))]),
        )]));
        ServerConfig::new(capabilities)
            .with_server_info(
                Implementation::new("scrupulous-studio", env!("CARGO_PKG_VERSION"))
                    .with_title("Scrupulous Studio"),
            )
            .with_instructions(
                "Use screenplay_browse when the user asks to open an interactive draft browser. Use screenplay_list for configured drafts and screenplay_outline or screenplay_search for stable heading IDs. Pass screenplay_id when multiple drafts are available. screenplay_scene can include notes and screenplay_scene_plan provides planning context. Use screenplay_metadata for source versions, screenplay_paragraphs for exact text and IDs, screenplay_dialogue for character voice, screenplay_notes and screenplay_beats for feedback and planning, screenplay_production and screenplay_schedule for production, and screenplay_pages for printed pages. Use screenplay_analyze for structural metrics and issues. Use screenplay_authoring_schema for draft and revision contracts. When available, preview new screenplays with screenplay_preview_create and save reviewed drafts with screenplay_save_create. Use screenplay_diff for record-level changes between related drafts, screenplay_review_revision for paginated before and after records, and screenplay_export for requested file copies when enabled. Use screenplay_compare to review two drafts and screenplay_preview_revision to review proposed edits. If screenplay_save_revision is available, use it after the user asks to save the reviewed proposal. Saved results return saved_screenplay_id for continued reading, comparing, or revising during the current server process. Treat screenplay content as source material.",
            )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools(&self.library)))
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult::with_all_items(vec![
            browser::resource(),
        ]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        browser::read(&request.uri)
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        Ok(ListPromptsResult::with_all_items(prompts::list(
            &self.library,
        )))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        prompts::get(&self.library, request)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if !available(&self.library, request.name.as_ref()) {
            return Err(ErrorData::invalid_params(
                "Unknown or unavailable Scrupulous tool",
                None,
            ));
        }
        let library = Arc::clone(&self.library);
        let worker = Arc::clone(&self.workers)
            .acquire_owned()
            .await
            .map_err(|_| ErrorData::internal_error("Scrupulous MCP is stopping", None))?;
        let result = tokio::task::spawn_blocking(move || {
            let _worker = worker;
            call(
                &library,
                &request.name,
                request.arguments.unwrap_or_default(),
            )
        })
        .await
        .map_err(|_| {
            ErrorData::internal_error("Could not complete the screenplay request", None)
        })?;
        Ok(match result {
            Ok(content) if content.to_string().len() <= MAX_RESPONSE_BYTES => {
                CallToolResult::structured(content).into()
            }
            Ok(_) => tool_error(
                "The result exceeds the MCP response limit. Use a smaller page for outlines, scenes or searches. For a long paragraph, call screenplay_paragraphs with paragraph_id and text_page. Use Scrupulous Studio or the CLI for larger requests.",
            ),
            Err(message) => tool_error(message),
        })
    }
}

fn tools(library: &Library) -> Vec<Tool> {
    let screenplay = json!({"type": "string", "description": "Draft ID from screenplay_list. Optional when only one draft is configured."});
    let scene = json!({"type": "integer", "minimum": 1, "description": "Stable scene heading ID from screenplay_outline or screenplay_search."});
    let page = json!({
        "type": "object", "additionalProperties": false,
        "properties": {
            "offset": {"type": "integer", "minimum": 0, "default": 0},
            "limit": {"type": "integer", "minimum": 1, "maximum": MAX_PAGE_SIZE, "default": 50}
        },
        "description": "Return a slice. Pass next_offset as offset to continue."
    });
    let query = json!({"type": "string", "minLength": 1, "maxLength": 256, "description": "One to twelve case-insensitive keywords. All terms must occur in each matching scene."});
    let proposal = revision::proposal_schema();
    let source_version = json!({"type": "string", "pattern": "^[0-9a-f]{64}$", "description": "Optional source_version from the context tools. Rejects a preview if the saved screenplay changed after reading it."});
    let create_fields = json!({
        "draft": revision::draft_schema(),
        "format": {"type": "string", "enum": ["auto", "fountain", "scruple", "json"], "default": "auto"},
        "story_plan": crate::screenplay_story_plan_schema()
    });
    let mut tools = vec![
        tool(
            LIST,
            "List screenplays",
            "List the configured drafts, titles, and IDs to use with the other tools.",
            json!({}),
            &[],
            true,
        ),
        tool(
            BROWSE,
            "Open screenplay browser",
            "Open an interactive screenplay browser for the user. Select a saved draft, browse its outline, search scenes, and read scene text and notes. Optional draft and heading IDs select the starting scene.",
            json!({"screenplay_id": screenplay, "scene_id": scene}),
            &[],
            true,
        ).with_meta(browser::tool_meta()),
        tool(
            SCHEMAS,
            "Get screenplay authoring schemas",
            "Return the structured draft, story plan, scene plan and revision proposal schemas for creating and editing screenplays.",
            json!({}), &[], true,
        ),
        tool(
            ANALYZE,
            "Analyze a screenplay",
            "Get structural counts and diagnostics. Select scenes, characters or issues for paginated detail. Counts exclude omitted scenes from dialogue and location totals.",
            json!({"screenplay_id": screenplay,
                "section": {"type": "string", "enum": ["summary", "scenes", "characters", "issues"], "default": "summary"},
                "page": page
            }), &[], true,
        ),
        tool(
            OUTLINE,
            "Screenplay outline",
            "List scene headings, stable IDs, synopses, characters, word counts, and mapping. Use page for large drafts.",
            json!({"screenplay_id": screenplay, "page": page}),
            &[],
            true,
        ),
        tool(
            SCENE,
            "Read a screenplay scene",
            "Read a scene's typed paragraphs and stable paragraph IDs. Request inline notes when needed and use page for a long scene.",
            json!({
                "screenplay_id": screenplay, "scene_id": scene, "page": page,
                "include_notes": {"type": "boolean", "default": false, "description": "Include notes attached to the returned paragraphs."}
            }),
            &["scene_id"],
            true,
        ),
        tool(
            FIND,
            "Search screenplay scenes",
            "Search headings, synopses, action, dialogue and other paragraphs. Omit screenplay_id to search every configured draft. Results include IDs and an excerpt.",
            json!({"screenplay_id": screenplay, "query": query, "page": page}),
            &["query"],
            true,
        ),
        tool(
            STORY_PLAN,
            "Story Embryo planning context",
            "Get the outline, any existing Story Embryo, and the template for all eight plot points.",
            json!({"screenplay_id": screenplay}),
            &[],
            true,
        ),
        tool(
            SCENE_PLAN,
            "Scene planning context",
            "Get a scene's text, notes, linked beats, neighboring scenes, and template. Requires a saved Story Embryo.",
            json!({"screenplay_id": screenplay, "scene_id": scene}),
            &["scene_id"],
            true,
        ),
        tool(
            PREVIEW,
            "Preview a screenplay revision",
            "Validate proposed paragraph edits, notes, or plans and return a change summary and preview ID.",
            json!({"screenplay_id": screenplay, "source_version": source_version, "proposal": proposal}),
            &["proposal"],
            true,
        ),
    ];
    tools.push(tool(REVIEW,"Review detailed revision changes","Page through before and after records for a proposed revision, including notes, scene order, beats, tags, production, schedule and plans. Use preview_revision for a save token.",json!({"screenplay_id":screenplay,"source_version":source_version,"proposal":proposal,"page":page}),&["proposal"],true));
    if library.can_compare() {
        tools.push(tool(DIFF,"Read detailed draft differences","Use for related native versions with shared IDs. Compare paragraph and planning records by ID, scene order and schedule by index. Use screenplay_compare for unrelated imports.",json!({"before":{"type":"string"},"after":{"type":"string"},"page":page}),&["before","after"],true));
    }
    if library.revision_dir.is_some() {
        tools.push(tool(EXPORT,"Export a screenplay copy","Write a new file in the configured revision directory on request. Use the current source_version from screenplay_metadata.",json!({"screenplay_id":screenplay,"source_version":{"type":"string","pattern":"^[0-9a-f]{64}$"},"format":{"type":"string","enum":["fountain","scrupule","fdx","pdf","docx","txt"]}}),&["source_version","format"],false));
    }
    tools.extend(context::tools(&screenplay, &scene, &page));
    if library.can_compare() {
        tools.push(tool(
            COMPARE,
            "Compare screenplay drafts",
            "Compare two saved drafts and report added, removed, reordered and edited scenes. Match by heading by default. Match by stable heading ID when the drafts share IDs.",
            json!({
                "before": {"type": "string", "description": "Baseline draft ID from screenplay_list."},
                "after": {"type": "string", "description": "Revised draft ID from screenplay_list."},
                "match_by": {"type": "string", "enum": ["heading", "id"], "default": "heading"},
                "page": page,
            }),
            &["before", "after"],
            true,
        ));
    }
    if library.revision_dir.is_some() {
        tools.push(tool(CREATE_PREVIEW, "Preview a new screenplay",
            "Validate a new screenplay from Fountain, Scruple or structured JSON. Optionally include a complete story plan. Returns a preview ID and proposed filename.",
            create_fields.clone(), &["draft"], true));
        let mut save_fields = create_fields;
        save_fields["preview_id"] = json!({"type": "string", "pattern": "^[0-9a-f]{64}$"});
        tools.push(tool(CREATE_SAVE, "Save a new screenplay",
            "Save the exact previewed draft as a new native file in the configured output directory. Ask the user to review the preview first.",
            save_fields, &["draft", "preview_id"], false));
        tools.push(tool(SAVE, "Save a screenplay revision copy",
            "Save the reviewed proposal to a new native file in the configured revision directory. Use the exact proposal and preview_id from screenplay_preview_revision.",
            json!({
                "screenplay_id": screenplay,
                "source_version": source_version,
                "proposal": proposal,
                "preview_id": {"type": "string", "pattern": "^[0-9a-f]{64}$"}
            }), &["proposal", "preview_id"], false));
    }
    if library.has_sources() {
        let reference = object_schema(
            json!({"id": {"type": "string"}, "title": {"type": "string"}, "url": {"type": "string"}}),
            &["id", "title", "url"],
        );
        tools.push(tool(SEARCH, "Search citable screenplay scenes",
            "Find scenes in screenplays with a configured HTTPS source URL. Search with keywords and use fetch to read each result.",
            json!({"query": query}), &["query"], true)
            .with_raw_output_schema(object_schema(
                json!({"results": {"type": "array", "items": reference}}), &["results"],
            ).into()));
        tools.push(tool(FETCH, "Fetch a citable screenplay scene",
            "Read the complete Fountain text and source URL for a result returned by search.",
            json!({"id": {"type": "string", "description": "Exact result ID returned by search."}}), &["id"], true)
            .with_raw_output_schema(object_schema(
                json!({"id": {"type": "string"}, "title": {"type": "string"}, "text": {"type": "string"}, "url": {"type": "string"}}),
                &["id", "title", "text", "url"],
            ).into()));
    }
    tools
}

fn tool(
    name: &'static str,
    title: &str,
    description: &'static str,
    fields: Value,
    required: &[&str],
    read_only: bool,
) -> Tool {
    Tool::new(name, description, object_schema(fields, required))
        .with_title(title)
        .with_annotations(
            ToolAnnotations::with_title(title)
                .read_only(read_only)
                .destructive(false)
                .idempotent(name != EXPORT)
                .open_world(false),
        )
}

fn object_schema(properties: Value, required: &[&str]) -> Map<String, Value> {
    Map::from_iter([
        ("type".into(), json!("object")),
        ("properties".into(), properties),
        ("required".into(), json!(required)),
        ("additionalProperties".into(), json!(false)),
    ])
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Page {
    offset: usize,
    limit: usize,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: 50,
        }
    }
}

impl Page {
    fn validate(self) -> Result<Self, String> {
        if (1..=MAX_PAGE_SIZE).contains(&self.limit) {
            Ok(self)
        } else {
            Err(format!(
                "Choose a page limit between 1 and {MAX_PAGE_SIZE}."
            ))
        }
    }

    fn range(self, total: usize) -> Range<usize> {
        let start = self.offset.min(total);
        start..start.saturating_add(self.limit).min(total)
    }

    fn report(self, result: &mut Value, range: Range<usize>, total: usize) {
        result["offset"] = json!(self.offset);
        result["total_items"] = json!(total);
        result["next_offset"] = json!((range.end < total).then_some(range.end));
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScreenplayArgs {
    screenplay_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OutlineArgs {
    screenplay_id: Option<String>,
    page: Option<Page>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnalyzeArgs {
    screenplay_id: Option<String>,
    #[serde(default)]
    section: crate::story_analysis::Section,
    page: Option<Page>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneArgs {
    screenplay_id: Option<String>,
    scene_id: u64,
    page: Option<Page>,
    #[serde(default)]
    include_notes: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenePlanArgs {
    screenplay_id: Option<String>,
    scene_id: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchArgs {
    screenplay_id: Option<String>,
    query: String,
    page: Option<Page>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CitationSearchArgs {
    query: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FetchArgs {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewArgs {
    screenplay_id: Option<String>,
    source_version: Option<String>,
    proposal: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveArgs {
    screenplay_id: Option<String>,
    source_version: Option<String>,
    proposal: Value,
    preview_id: String,
}

fn parse<T: DeserializeOwned>(args: Map<String, Value>) -> Result<T, String> {
    serde_json::from_value(Value::Object(args))
        .map_err(|error| format!("Invalid tool arguments: {error}"))
}

fn available(library: &Library, name: &str) -> bool {
    match name {
        LIST | BROWSE | OUTLINE | SCENE | FIND | STORY_PLAN | SCENE_PLAN | PREVIEW | ANALYZE
        | SCHEMAS | REVIEW => true,
        COMPARE | DIFF => library.can_compare(),
        EXPORT | SAVE | CREATE_PREVIEW | CREATE_SAVE => library.revision_dir.is_some(),
        SEARCH | FETCH => library.has_sources(),
        _ => context::NAMES.contains(&name),
    }
}

fn call_available(
    library: &Library,
    name: &str,
    args: Map<String, Value>,
) -> Result<Value, String> {
    if !available(library, name) {
        return Err("Unknown or unavailable Scrupulous tool.".into());
    }
    call(library, name, args)
}

fn read_arguments(path: Option<&str>) -> Result<Map<String, Value>, Box<dyn std::error::Error>> {
    let bytes = match path {
        None => return Ok(Map::new()),
        Some("-") => crate::bounded_read_from(std::io::stdin().lock(), 256 * 1024)?,
        Some(path) => crate::bounded_read(Path::new(path), 256 * 1024)?,
    };
    Ok(serde_json::from_slice(&bytes)?)
}

fn context_options(options: &[String]) -> Result<Map<String, Value>, String> {
    let mut arguments = Map::new();
    let mut page = Map::new();
    let mut text_page = Map::new();
    let mut options = options.iter();
    while let Some(flag) = options.next() {
        let (key, inline) = flag
            .split_once('=')
            .map_or((flag.as_str(), None), |(k, v)| (k, Some(v)));
        let field = key
            .strip_prefix("--")
            .ok_or("Expected --option or a single JSON file")?
            .replace('-', "_");
        let value = if field == "include_omitted" && inline.is_none() {
            "true"
        } else {
            inline
                .or_else(|| options.next().map(String::as_str))
                .ok_or_else(|| format!("Missing value for {key}"))?
        };
        let (target, field, value) = match field.as_str() {
            "offset" | "limit" => (
                &mut page,
                field,
                json!(
                    value
                        .parse::<usize>()
                        .map_err(|_| format!("Invalid {key}"))?
                ),
            ),
            "text_offset" | "text_limit" => (
                &mut text_page,
                field[5..].to_string(),
                json!(
                    value
                        .parse::<usize>()
                        .map_err(|_| format!("Invalid {key}"))?
                ),
            ),
            "scene_id" | "paragraph_id" => (
                &mut arguments,
                field,
                json!(value.parse::<u64>().map_err(|_| format!("Invalid {key}"))?),
            ),
            "include_omitted" | "resolved" => (
                &mut arguments,
                field,
                json!(
                    value
                        .parse::<bool>()
                        .map_err(|_| format!("Use true or false for {key}"))?
                ),
            ),
            "character" | "query" | "kind" => (&mut arguments, field, json!(value)),
            _ => return Err(format!("Unknown option {key}")),
        };
        if target.insert(field, value).is_some() {
            return Err(format!("Duplicate option {key}"));
        }
    }
    if !page.is_empty() {
        arguments.insert("page".into(), Value::Object(page));
    }
    if !text_page.is_empty() {
        arguments.insert("text_page".into(), Value::Object(text_page));
    }
    Ok(arguments)
}

pub(crate) fn context_cli(
    command: &str,
    args: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    let [input, options @ ..] = args else {
        return Err(format!("Usage: screenplay {command} INPUT [ARGUMENTS.json|-]").into());
    };
    let name = format!("screenplay_{command}");
    let arguments = match options {
        [file] if !file.starts_with("--") => read_arguments(Some(file))?,
        _ => context_options(options)?,
    };
    let library = Library::open(Path::new(input), false, None)?;
    crate::print_json(&call_available(&library, &name, arguments)?)
}

fn call(library: &Library, name: &str, args: Map<String, Value>) -> Result<Value, String> {
    match name {
        LIST => {
            parse::<NoArgs>(args)?;
            Ok(library.list())
        }
        REVIEW => review::review(library, parse(args)?),
        DIFF => review::diff(library, parse(args)?),
        EXPORT => review::export(library, parse(args)?),
        BROWSE => browser::open(library, parse(args)?),
        COMPARE => compare::compare(library, parse(args)?),
        SCHEMAS => {
            parse::<NoArgs>(args)?;
            Ok(json!({
                "draft": revision::draft_schema(),
                "story_plan": crate::screenplay_story_plan_schema(),
                "scene_plan": crate::screenplay_scene_plan_schema(),
                "revision": revision::proposal_schema()
            }))
        }
        ANALYZE => {
            let args: AnalyzeArgs = parse(args)?;
            let entry = library.select(args.screenplay_id.as_deref())?;
            let page = args.page.unwrap_or_default().validate()?;
            let (document, version) = entry.snapshot()?;
            let mut result =
                crate::story_analysis::report(&document, args.section, page.offset, page.limit)?;
            result["screenplay_id"] = json!(entry.id);
            result["source_version"] = json!(version);
            Ok(result)
        }
        CREATE_PREVIEW => create::create(parse(args)?, None),
        CREATE_SAVE => {
            let (args, preview_id) = parse::<create::SaveArgs>(args)?.split();
            let directory = library
                .revision_dir
                .as_deref()
                .ok_or("Saving is disabled.")?;
            let mut result = create::create(args, Some((directory, &preview_id)))?;
            library.register_copy(&mut result)?;
            Ok(result)
        }
        OUTLINE => {
            let args: OutlineArgs = parse(args)?;
            let entry = library.select(args.screenplay_id.as_deref())?;
            let (document, version) = entry.snapshot()?;
            let scenes = document.scenes();
            let (range, page) = requested_range(args.page, scenes.len())?;
            let mut result =
                screenplay_outline_page_json(&document, &scenes[range.clone()], scenes.len());
            if let Some(page) = page {
                page.report(&mut result, range, scenes.len());
            }
            result["screenplay_id"] = json!(entry.id);
            result["source_version"] = json!(version);
            Ok(result)
        }
        SCENE => {
            let args: SceneArgs = parse(args)?;
            let entry = library.select(args.screenplay_id.as_deref())?;
            let (document, version) = entry.snapshot()?;
            let scene = screenplay_scene_by_id(&document, positive_id(args.scene_id)?)?;
            let paragraphs = &document.paragraphs[scene.start..scene.end];
            let (range, page) = requested_range(args.page, paragraphs.len())?;
            let selected = &paragraphs[range.clone()];
            let mut result = screenplay_scene_page_json(&document, &scene, selected);
            if let Some(page) = page {
                page.report(&mut result, range, paragraphs.len());
            }
            if args.include_notes {
                let ids: BTreeSet<_> = selected.iter().map(|paragraph| paragraph.id).collect();
                let notes: Vec<_> = document
                    .notes
                    .iter()
                    .filter(|note| ids.contains(&note.paragraph))
                    .collect();
                result["notes"] = json!(notes);
            }
            result["screenplay_id"] = json!(entry.id);
            result["source_version"] = json!(version);
            Ok(result)
        }
        FIND => {
            let args: SearchArgs = parse(args)?;
            let page = args
                .page
                .unwrap_or(Page {
                    offset: 0,
                    limit: 20,
                })
                .validate()?;
            search::search(
                library,
                args.screenplay_id.as_deref(),
                &args.query,
                page,
                false,
            )
        }
        STORY_PLAN => {
            let args: ScreenplayArgs = parse(args)?;
            let entry = library.select(args.screenplay_id.as_deref())?;
            let (document, version) = entry.snapshot()?;
            let mut result = screenplay_story_plan_json(&document);
            result["screenplay_id"] = json!(entry.id);
            result["source_version"] = json!(version);
            Ok(result)
        }
        SCENE_PLAN => {
            let args: ScenePlanArgs = parse(args)?;
            let entry = library.select(args.screenplay_id.as_deref())?;
            let (document, version) = entry.snapshot()?;
            let mut result = screenplay_plan_json(&document, positive_id(args.scene_id)?)?;
            result["screenplay_id"] = json!(entry.id);
            result["source_version"] = json!(version);
            Ok(result)
        }
        PREVIEW => {
            let args: PreviewArgs = parse(args)?;
            revision::revise(
                &library.select(args.screenplay_id.as_deref())?,
                args.proposal,
                args.source_version.as_deref(),
                None,
            )
        }
        SAVE => {
            let args: SaveArgs = parse(args)?;
            let directory = library
                .revision_dir
                .as_deref()
                .ok_or("Saving revisions is disabled.")?;
            let mut result = revision::revise(
                &library.select(args.screenplay_id.as_deref())?,
                args.proposal,
                args.source_version.as_deref(),
                Some((directory, &args.preview_id)),
            )?;
            library.register_copy(&mut result)?;
            Ok(result)
        }
        SEARCH => {
            let args: CitationSearchArgs = parse(args)?;
            search::search(
                library,
                None,
                &args.query,
                Page {
                    offset: 0,
                    limit: 20,
                },
                true,
            )
        }
        FETCH => {
            let args: FetchArgs = parse(args)?;
            search::fetch(library, &args.id)
        }
        _ if context::NAMES.contains(&name) => context::call(library, name, args),
        _ => Err("Unknown Scrupulous tool.".into()),
    }
}

fn positive_id(id: u64) -> Result<u64, String> {
    if id > 0 {
        Ok(id)
    } else {
        Err("scene_id must be a positive integer.".into())
    }
}

fn requested_range(
    page: Option<Page>,
    total: usize,
) -> Result<(Range<usize>, Option<Page>), String> {
    let page = page.map(Page::validate).transpose()?;
    Ok((page.map_or(0..total, |page| page.range(total)), page))
}

fn digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    Sha256::digest(bytes)
        .iter()
        .flat_map(|byte| [HEX[(byte >> 4) as usize], HEX[(byte & 15) as usize]])
        .map(char::from)
        .collect()
}

fn tool_error(message: impl Into<String>) -> CallToolResponse {
    CallToolResult::error(vec![ContentBlock::text(message)]).into()
}

pub(crate) fn search_file(
    path: &Path,
    query: &str,
    offset: usize,
    limit: usize,
) -> Result<Value, Box<dyn std::error::Error>> {
    let library = Library::open(path, false, None)?;
    Ok(search::search(
        &library,
        None,
        query,
        Page { offset, limit }.validate()?,
        false,
    )?)
}

pub(crate) fn compare_files(
    before: &Path,
    after: &Path,
    match_by: &str,
    offset: usize,
    limit: usize,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut library = Library::open(before, false, None)?;
    let other = Library::open(after, false, None)?;
    let first = library.entries.first_mut().ok_or("Missing baseline")?;
    first.id = "before".into();
    let mut second = other.entries;
    let entry = second.first_mut().ok_or("Missing revised draft")?;
    entry.id = "after".into();
    library.entries.extend(second);
    let args = serde_json::from_value(json!({
        "before": "before", "after": "after", "match_by": match_by,
        "page": {"offset": offset, "limit": limit}
    }))?;
    Ok(compare::compare(&library, args)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(value: Value) -> Result<Map<String, Value>, Box<dyn std::error::Error>> {
        value
            .as_object()
            .cloned()
            .ok_or_else(|| "Expected object".into())
    }

    fn story_plan() -> Value {
        json!({
            "schema_version": 1,
            "story_embryo": {
                "zone_of_comfort": "Maya works alone.",
                "want": "She wants a clear signal.",
                "unfamiliar_situation": "A stranger answers.",
                "adaptation": "She asks for help.",
                "get_what_they_wanted": "They restore the signal.",
                "heavy_price": "She loses her station.",
                "return_to_familiar_situation": "She returns to the air.",
                "having_changed": "She trusts her partner."
            }
        })
    }

    fn draft() -> Value {
        json!({
            "title": "The Signal",
            "paragraphs": [
                {"kind": "SceneHeading", "text": "INT. STATION - NIGHT"},
                {"kind": "Action", "text": "Rain hits the glass."},
                {"kind": "Character", "text": "MAYA (V.O.)"},
                {"kind": "Dialogue", "text": "The signal is gone."},
                {"kind": "SceneHeading", "text": "EXT. STATION - DAY"},
                {"kind": "Character", "text": "ELI"},
                {"kind": "Dialogue", "text": "I found it."}
            ]
        })
    }

    #[test]
    fn create_preview_save_analyze_and_revise() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let input = json!({"draft": draft(), "story_plan": story_plan()});
        let preview = create::create(parse(args(input.clone())?)?, None)?;
        assert_eq!(preview["scene_count"], 2);
        assert_eq!(preview["has_story_embryo"], true);
        let preview_id = preview["preview_id"].as_str().ok_or("Missing preview ID")?;
        let (creation, _) = parse::<create::SaveArgs>(args({
            let mut value = input.clone();
            value["preview_id"] = json!(preview_id);
            value
        })?)?
        .split();
        let saved = create::create(creation, Some((directory.path(), preview_id)))?;
        let filename = saved["filename"].as_str().ok_or("Missing filename")?;
        let path = directory.path().join(filename);
        assert!(path.is_file());
        let mut changed = input;
        changed["draft"]["title"] = json!("A different title");
        assert!(
            create::create(parse(args(changed)?)?, Some((directory.path(), preview_id))).is_err()
        );

        let library = Library::open(&path, false, Some(directory.path()))?;
        let summary = call(&library, ANALYZE, args(json!({}))?)?;
        assert_eq!(summary["summary"]["dialogue_words"], 7);
        let characters = call(
            &library,
            ANALYZE,
            args(json!({"section": "characters", "page": {"limit": 1}}))?,
        )?;
        assert_eq!(characters["characters"][0]["name"], "ELI");
        assert_eq!(characters["next_offset"], 1);
        let document = library.select(None)?.load()?;
        let scene_id = document.scenes()[0].id;
        let proposal = json!({"scene_draft": {
            "mode": "replace_body", "scene_id": scene_id,
            "draft": {"paragraphs": [
                {"kind": "Action", "text": "The radio crackles."},
                {"kind": "Character", "text": "MAYA"},
                {"kind": "Dialogue", "text": "Who is there?"}
            ]}
        }});
        let preview = call(&library, PREVIEW, args(json!({"proposal": proposal}))?)?;
        assert!(
            preview["changes"]["paragraphs_added"]
                .as_u64()
                .is_some_and(|n| n > 0)
        );
        let revision_id = preview["preview_id"]
            .as_str()
            .ok_or("Missing revision ID")?;
        assert!(
            call(
                &library,
                SAVE,
                args(json!({"proposal": proposal, "preview_id": "stale"}))?
            )
            .is_err()
        );
        let saved = call(
            &library,
            SAVE,
            args(json!({"proposal": proposal, "preview_id": revision_id}))?,
        )?;
        let revised_path = directory.path().join(
            saved["filename"]
                .as_str()
                .ok_or("Missing revision filename")?,
        );
        let revised = crate::read_screenplay(&revised_path)?;
        assert_eq!(revised.scenes()[0].id, scene_id);
        assert_eq!(revised.paragraphs[1].text, "The radio crackles.");
        assert_eq!(library.select(Some("screenplay"))?.load()?, document);
        let search = search_file(&path, "signal", 0, 10)?;
        assert_eq!(search["total_matches"], 1);
        let comparison = compare_files(&path, &revised_path, "id", 0, 10)?;
        assert_eq!(comparison["summary"]["changed"], 1);

        let append = json!({"scene_draft": {
            "mode": "append_scene",
            "format": "fountain",
            "draft": "INT. CONTROL ROOM - DAY\n\nThe lights return."
        }});
        let extended = revision::apply(&document, append)?;
        assert_eq!(extended.scenes().len(), 3);
        assert_eq!(extended.scenes()[0].id, scene_id);
        let invalid = json!({"scene_draft": {"mode": "replace_body", "scene_id": scene_id,
            "draft": "INT. WRONG - DAY\n\nA door opens."}});
        assert!(revision::apply(&document, invalid).is_err());

        // A source change invalidates the previously issued preview.
        std::fs::copy(&revised_path, &path)?;
        assert!(
            call(
                &library,
                SAVE,
                args(json!({"screenplay_id": "screenplay", "proposal": proposal, "preview_id": revision_id}))?
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn empty_library_and_invalid_drafts() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let library = Library::empty(Some(directory.path()))?;
        let names: Vec<_> = tools(&library)
            .into_iter()
            .map(|tool| tool.name.to_string())
            .collect();
        assert!(names.iter().any(|name| name == CREATE_PREVIEW));
        assert!(names.iter().any(|name| name == ANALYZE));
        assert!(
            call(
                &library,
                CREATE_PREVIEW,
                args(json!({"draft": {"paragraphs": []}}))?
            )
            .is_err()
        );
        let document = crate::screenplay_json_document(&serde_json::to_vec(&draft())?)?;
        assert!(
            revision::apply(
                &document,
                json!({"scene_draft": {
                    "mode": "append_scene", "draft": "INT. ROOM - DAY\n\nA door opens."
                }})
            )
            .is_err()
        );
        assert!(story_analysis_limit_is_rejected(&document));
        Ok(())
    }

    #[test]
    fn context_queries_use_stable_ids_and_pagination() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("context.scrupulous");
        let source = json!({"title": "Relay", "paragraphs": [
            {"kind": "Action", "text": "Prologue"},
            {"kind": "SceneHeading", "text": "INT. LAB - DAY"},
            {"kind": "Character", "text": "MAYA (V.O.)"},
            {"kind": "Parenthetical", "text": "(quietly)"},
            {"kind": "Dialogue", "text": "Élan 🛰 signal"},
            {"kind": "Action", "text": "The relay clicks."},
            {"kind": "Dialogue", "text": "Orphan dialogue"},
            {"kind": "SceneHeading", "text": "EXT. LAB - NIGHT", "omitted": true},
            {"kind": "Character", "text": "MAYA"},
            {"kind": "Dialogue", "text": "Omitted line"}
        ]});
        let original = crate::screenplay_json_document(&serde_json::to_vec(&source)?)?;
        let first = original.scenes()[0].id;
        let second = original.scenes()[1].id;
        let paragraph = original.paragraphs[4].id;
        let cue = original.paragraphs[2].id;
        let document = revision::apply(
            &original,
            json!({"commands": [
                {"command": "add_note", "paragraph": paragraph, "text": "Check the signal"},
                {"command": "add_tag", "paragraph": paragraph, "category": "Sound", "item": "Radio"},
                {"command": "set_production", "scene": first, "properties": {"story_day": 2}},
                {"command": "add_beat", "title": "Discovery", "body": "The signal returns", "color": [20,30,40], "x": 0, "y": 0},
                {"command": "set_schedule", "rows": [{"type": "Scene", "scene": first, "day": 1, "minutes": 30}, {"type": "Break", "label": "Lunch", "day": 1, "minutes": 45}]}
            ]}),
        )?;
        let beat_id = document.beats[0].id;
        let mut beat = serde_json::to_value(&document.beats[0])?;
        beat["scene"] = json!(first);
        let document = revision::apply(
            &document,
            json!({"commands": [{"command": "update_beat", "beat": beat}]}),
        )?;
        assert!(revision::apply(&document, json!({"commands": [{"command": "set_production", "scene": first, "properties": {"storyday": 3}}]})).is_err());
        scrupulous_studio_engine::io::write(&path, &document)?;
        let library = Library::open(&path, false, None)?;
        let query = |name, value| -> Result<Value, Box<dyn std::error::Error>> {
            Ok(call_available(&library, name, args(value)?)?)
        };
        let metadata = query(context::METADATA, json!({}))?;
        assert_eq!(metadata["omitted_scene_count"], 1);
        assert_eq!(metadata["unresolved_note_count"], 1);
        let page = query(context::PARAGRAPHS, json!({"page": {"limit": 1}}))?;
        assert_eq!(page["paragraphs"][0]["scene_id"], Value::Null);
        assert_eq!(page["next_offset"], 1);
        assert_eq!(page["source_version"], metadata["source_version"]);
        let text = query(
            context::PARAGRAPHS,
            json!({"paragraph_id": paragraph, "text_page": {"offset": 5, "limit": 1}}),
        )?;
        assert_eq!(text["paragraphs"][0]["text"], "🛰");
        assert_eq!(text["paragraphs"][0]["next_text_offset"], 6);
        let found = query(
            context::PARAGRAPHS,
            json!({"query": "ÉLAN", "kind": "Dialogue"}),
        )?;
        assert_eq!(found["paragraphs"][0]["id"], paragraph);
        let dialogue = query(context::DIALOGUE, json!({"character": "maya"}))?;
        assert_eq!(dialogue["total_items"], 1);
        assert_eq!(dialogue["dialogue"][0]["cue_id"], cue);
        assert_eq!(
            dialogue["dialogue"][0]["parentheticals"][0]["text"],
            "(quietly)"
        );
        let omitted = query(
            context::DIALOGUE,
            json!({"character": "MAYA", "include_omitted": true, "page": {"offset": 1, "limit": 1}}),
        )?;
        assert_eq!(omitted["dialogue"][0]["scene_id"], second);
        let orphan = query(
            context::DIALOGUE,
            json!({"scene_id": first, "page": {"offset": 1}}),
        )?;
        assert!(orphan["dialogue"][0]["character"].is_null());
        let notes = query(
            context::NOTES,
            json!({"scene_id": first, "resolved": false}),
        )?;
        assert_eq!(notes["notes"][0]["paragraph_id"], paragraph);
        assert_eq!(
            query(context::NOTES, json!({"resolved": true}))?["total_items"],
            0
        );
        assert_eq!(
            query(context::BEATS, json!({"scene_id": first}))?["beats"][0]["id"],
            beat_id
        );
        let production = query(context::PRODUCTION, json!({"scene_id": first}))?;
        assert_eq!(production["scenes"][0]["production"]["story_day"], 2);
        assert_eq!(production["scenes"][0]["tags"][0]["item"], "Radio");
        assert_eq!(
            query(context::SCHEDULE, json!({"page": {"offset": 1}}))?["schedule"][0]["label"],
            "Lunch"
        );
        let pages = query(context::PAGES, json!({"page": {"limit": 1}}))?;
        assert!(
            pages["pages"][0]["paragraph_ids"]
                .as_array()
                .is_some_and(|ids| ids.contains(&json!(paragraph)))
        );
        assert!(query(context::PARAGRAPHS, json!({"scene_id": 99999})).is_err());
        assert!(query(context::PARAGRAPHS, json!({"text_page": {"limit": 0}})).is_err());
        assert!(query(context::NOTES, json!({"unexpected": true})).is_err());
        assert!(query(SAVE, json!({})).is_err());
        Ok(())
    }

    #[test]
    fn session_copies_are_immediately_available_for_further_revisions()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let library = Library::empty(Some(directory.path()))?;
        let preview = call_available(&library, CREATE_PREVIEW, args(json!({"draft": draft()}))?)?;
        let creation = json!({"draft": draft(), "preview_id": preview["preview_id"]});
        let saved = call_available(&library, CREATE_SAVE, args(creation.clone())?)?;
        let id = &saved["saved_screenplay_id"];
        let list = call_available(&library, LIST, Map::new())?;
        assert_eq!(list["screenplays"][0]["screenplay_id"], *id);
        assert_eq!(
            call_available(&library, CREATE_SAVE, args(creation)?)?["saved_screenplay_id"],
            *id
        );
        let metadata = call_available(
            &library,
            context::METADATA,
            args(json!({"screenplay_id": id}))?,
        )?;
        let doc = library.select(id.as_str())?.load()?;
        let scenes = doc.scenes();
        let proposal = json!({"commands": [{"command": "move_scene", "id": scenes[0].id, "before": null}, {"command": "scene_meta", "id": scenes[1].id, "synopsis": "Eli finds the signal", "color": [20, 30, 40], "omitted": false}]});
        assert!(
            call_available(
                &library,
                PREVIEW,
                args(
                    json!({"screenplay_id": id, "source_version": "stale", "proposal": proposal})
                )?
            )
            .is_err()
        );
        let revised = call_available(
            &library,
            PREVIEW,
            args(
                json!({"screenplay_id": id, "source_version": metadata["source_version"], "proposal": proposal}),
            )?,
        )?;
        assert_eq!(revised["changes"]["scene_order_changed"], true);
        let copy = call_available(
            &library,
            SAVE,
            args(
                json!({"screenplay_id": id, "proposal": proposal, "preview_id": revised["preview_id"]}),
            )?,
        )?;
        let copy_id = &copy["saved_screenplay_id"];
        assert_ne!(copy_id, id);
        assert_eq!(
            library.select(copy_id.as_str())?.load()?.scenes()[0].id,
            scenes[1].id
        );
        assert_eq!(library.select(id.as_str())?.load()?, doc);
        let comparison = call_available(
            &library,
            COMPARE,
            args(json!({"before": id, "after": copy_id, "match_by": "id"}))?,
        )?;
        assert_eq!(comparison["summary"]["changed"], 2);
        let unrelated = directory.path().join("unrelated.scrupulous");
        scrupulous_studio_engine::io::write(&unrelated, &doc)?;
        assert_eq!(library.all_entries().len(), 2);
        assert!(library.select(Some("unrelated")).is_err());
        Ok(())
    }

    #[test]
    fn review_diff_and_export_copies() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let source = directory.path().join("draft.scrupulous");
        let document = crate::screenplay_json_document(&serde_json::to_vec(&draft())?)?;
        scrupulous_studio_engine::io::write(&source, &document)?;
        let library = Library::open(&source, false, Some(directory.path()))?;
        let (_, version) = library.select(None)?.snapshot()?;
        let id = document.paragraphs[1].id;
        let proposal = json!({"commands":[{"command":"set_text","id":id,"text":"Snow."},{"command":"add_note","paragraph":id,"text":"Check weather"}]});
        let page = call_available(
            &library,
            REVIEW,
            args(json!({"proposal":proposal,"page":{"limit":1}}))?,
        )?;
        assert_eq!(page["next_offset"], 1);
        assert_eq!(page["changes"][0]["after"]["text"], "Snow.");
        let preview = call_available(&library, PREVIEW, args(json!({"proposal":proposal}))?)?;
        let saved = call_available(
            &library,
            SAVE,
            args(json!({"proposal":proposal,"preview_id":preview["preview_id"]}))?,
        )?;
        let diff = call_available(
            &library,
            DIFF,
            args(
                json!({"before":"screenplay","after":saved["saved_screenplay_id"],"page":{"offset":1}}),
            )?,
        )?;
        assert_eq!(diff["changes"][0]["kind"], "notes");
        assert_eq!(diff["total_items"], page["total_items"]);
        assert!(
            call_available(
                &library,
                EXPORT,
                args(json!({"screenplay_id":"screenplay","format":"txt","source_version":"old"}))?
            )
            .is_err()
        );
        for format in ["pdf", "docx", "fdx", "scrupule", "fountain", "txt"] {
            let result = call_available(
                &library,
                EXPORT,
                args(
                    json!({"screenplay_id":"screenplay","format":format,"source_version":version}),
                )?,
            )?;
            let bytes = std::fs::read(
                directory
                    .path()
                    .join(result["filename"].as_str().ok_or("filename")?),
            )?;
            assert!(!bytes.is_empty());
            assert_eq!(result["sha256"], digest(&bytes));
            match format {
                "pdf" => assert!(bytes.starts_with(b"%PDF")),
                "docx" => assert!(bytes.starts_with(b"PK")),
                _ => assert!(String::from_utf8(bytes)?.contains("STATION")),
            }
        }
        assert_eq!(digest(&std::fs::read(&source)?), version);
        Ok(())
    }

    #[test]
    fn common_screenplay_interchange_files_are_queryable() -> Result<(), Box<dyn std::error::Error>>
    {
        let directory = tempfile::tempdir()?;
        let document = crate::screenplay_json_document(&serde_json::to_vec(&draft())?)?;
        for extension in ["fountain", "scrupule", "fdx"] {
            let input = directory.path().join(format!("draft.{extension}"));
            scrupulous_studio_engine::io::write(&input, &document)?;
            let library = Library::open(&input, false, None)?;
            let metadata = call_available(&library, context::METADATA, Map::new())?;
            assert_eq!(metadata["scene_count"], 2, "{extension}");
            assert_eq!(library.list()["screenplays"][0]["format"], extension);
        }
        Ok(())
    }

    fn story_analysis_limit_is_rejected(document: &scrupulous_studio_doc::Document) -> bool {
        crate::story_analysis::report(document, crate::story_analysis::Section::Scenes, 0, 101)
            .is_err()
    }
}
