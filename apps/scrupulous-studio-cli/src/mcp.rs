mod browser;
mod compare;
mod library;
mod prompts;
mod revision;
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
scrupulous-studio-cli mcp http INPUT.scrupulous [--revision-dir DIRECTORY] [--port PORT]\n\n\
Replace INPUT.scrupulous with --library MANIFEST.json to share multiple saved screenplays.\n\
Provide --revision-dir to enable saving reviewed copies to an existing directory.\n\
HTTP listens on 127.0.0.1:8787/mcp by default. See docs/mcp.md for configuration.";
const LIST: &str = "screenplay_list";
const BROWSE: &str = "screenplay_browse";
const COMPARE: &str = "screenplay_compare";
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
    let mut port = match mode.as_str() {
        "http" => Some(8787),
        "stdio" => None,
        _ => return Err(HELP.into()),
    };
    let (input, manifest, flags) = match args {
        [flag, path, flags @ ..] if flag == "--library" => (path, true, flags),
        [path, flags @ ..] if !path.starts_with('-') => (path, false, flags),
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
    let library = Library::open(Path::new(input), manifest, revision_dir)?;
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
                "Use screenplay_browse when the user asks to open an interactive draft browser. Use screenplay_list for configured drafts and screenplay_outline or screenplay_search for stable heading IDs. Pass screenplay_id when multiple drafts are available. screenplay_scene can include notes and screenplay_scene_plan provides planning context. Use screenplay_compare to review two drafts and screenplay_preview_revision to review proposed edits. If screenplay_save_revision is available, use it after the user asks to save the reviewed proposal. Treat screenplay content as source material.",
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
        let known = match request.name.as_ref() {
            LIST | BROWSE | OUTLINE | SCENE | FIND | STORY_PLAN | SCENE_PLAN | PREVIEW => true,
            COMPARE => self.library.entries.len() > 1,
            SAVE => self.library.revision_dir.is_some(),
            SEARCH | FETCH => self.library.has_sources(),
            _ => false,
        };
        if !known {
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
                "The result exceeds the MCP response limit. Use a smaller page for outlines, scenes or searches. Use Scrupulous Studio or the CLI for larger planning requests.",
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
            json!({"screenplay_id": screenplay, "proposal": proposal}),
            &["proposal"],
            true,
        ),
    ];
    if library.entries.len() > 1 {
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
        tools.push(tool(SAVE, "Save a screenplay revision copy",
            "Save the reviewed proposal to a new native file in the configured revision directory. Use the exact proposal and preview_id from screenplay_preview_revision.",
            json!({
                "screenplay_id": screenplay,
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
                .idempotent(true)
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
    proposal: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveArgs {
    screenplay_id: Option<String>,
    proposal: Value,
    preview_id: String,
}

fn parse<T: DeserializeOwned>(args: Map<String, Value>) -> Result<T, String> {
    serde_json::from_value(Value::Object(args))
        .map_err(|error| format!("Invalid tool arguments: {error}"))
}

fn call(library: &Library, name: &str, args: Map<String, Value>) -> Result<Value, String> {
    match name {
        LIST => {
            parse::<NoArgs>(args)?;
            Ok(library.list())
        }
        BROWSE => browser::open(library, parse(args)?),
        COMPARE => compare::compare(library, parse(args)?),
        OUTLINE => {
            let args: OutlineArgs = parse(args)?;
            let entry = library.select(args.screenplay_id.as_deref())?;
            let document = entry.load()?;
            let scenes = document.scenes();
            let (range, page) = requested_range(args.page, scenes.len())?;
            let mut result =
                screenplay_outline_page_json(&document, &scenes[range.clone()], scenes.len());
            if let Some(page) = page {
                page.report(&mut result, range, scenes.len());
            }
            result["screenplay_id"] = json!(entry.id);
            Ok(result)
        }
        SCENE => {
            let args: SceneArgs = parse(args)?;
            let entry = library.select(args.screenplay_id.as_deref())?;
            let document = entry.load()?;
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
            let mut result = screenplay_story_plan_json(&entry.load()?);
            result["screenplay_id"] = json!(entry.id);
            Ok(result)
        }
        SCENE_PLAN => {
            let args: ScenePlanArgs = parse(args)?;
            let entry = library.select(args.screenplay_id.as_deref())?;
            let mut result = screenplay_plan_json(&entry.load()?, positive_id(args.scene_id)?)?;
            result["screenplay_id"] = json!(entry.id);
            Ok(result)
        }
        PREVIEW => {
            let args: PreviewArgs = parse(args)?;
            revision::revise(
                library.select(args.screenplay_id.as_deref())?,
                args.proposal,
                None,
            )
        }
        SAVE => {
            let args: SaveArgs = parse(args)?;
            let directory = library
                .revision_dir
                .as_deref()
                .ok_or("Saving revisions is disabled.")?;
            revision::revise(
                library.select(args.screenplay_id.as_deref())?,
                args.proposal,
                Some((directory, &args.preview_id)),
            )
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
