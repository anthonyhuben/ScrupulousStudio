# Connect Scrupulous to Claude and ChatGPT

The Scrupulous Studio CLI serves explicitly configured native `.scrupulous`, Fountain `.fountain`, Scruple `.scrupule`, and Final Draft `.fdx` screenplays through MCP. A connected client can analyze story structure, browse and search scenes, compare drafts, read planning material, and preview revisions against the latest saved draft. It can also read individual paragraphs, character dialogue, notes, beats, production data, shooting schedules, and rendered print pages. Creating and saving native copies is opt-in. Imported drafts receive stable IDs for the current file contents; use native copies for ongoing edits that preserve IDs across versions.

Build from the `ScrupulousStudio` workspace directory. Use absolute paths for both the binary and the screenplay when configuring a client.

```sh
cargo build --locked -p scrupulous-studio-cli
```

The binary is at `target/debug/scrupulous-studio-cli` by default. Run `scrupulous-studio-cli mcp --help` for the launch options.

## Claude Desktop and Claude Code

For Claude Desktop, merge this entry into `claude_desktop_config.json`, then quit and reopen Claude. On macOS, Claude stores the file in `~/Library/Application Support/Claude/`. [Local MCP host setup](https://py.sdk.modelcontextprotocol.io/get-started/real-host/)

```json
{
  "mcpServers": {
    "scrupulous": {
      "command": "/absolute/path/to/scrupulous-studio-cli",
      "args": ["mcp", "stdio", "/absolute/path/to/draft.scrupulous"]
    }
  }
}
```

For Claude Code, run the following command with your paths and check the connection with `/mcp`. [Claude Code MCP setup](https://code.claude.com/docs/en/mcp#option-3-add-a-local-stdio-server)

```sh
claude mcp add --transport stdio scrupulous -- \
  /absolute/path/to/scrupulous-studio-cli mcp stdio "/absolute/path/to/draft.scrupulous"
```

## ChatGPT

To connect a private draft from an eligible ChatGPT workspace, configure an OpenAI Secure MCP Tunnel. Use the same local executable and `mcp stdio` arguments as above for the tunnel's stdio target. In ChatGPT **Plugins**, choose **Add custom MCP server**, select **Tunnel** under **Connection**, and choose the configured tunnel. [Secure MCP Tunnel setup](https://developers.openai.com/api/docs/guides/secure-mcp-tunnels#connect-from-chatgpt)

## Streamable HTTP

Run the HTTP server for a local MCP client, an HTTP tunnel target, or a deployment behind an authenticated HTTPS gateway. [ChatGPT custom MCP servers](https://developers.openai.com/api/docs/guides/custom-mcp-server) · [Claude remote connectors](https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp)

```sh
scrupulous-studio-cli mcp http "/absolute/path/to/draft.scrupulous" --port 8787
```

The endpoint is `http://127.0.0.1:8787/mcp`. It listens only on loopback and expects a loopback `Host` header. Put authentication at the HTTPS gateway when deploying for direct cloud access. Enter the gateway's full HTTPS `/mcp` URL when adding the ChatGPT plugin or Claude custom connector.

## Share several drafts

Create a JSON manifest with up to 32 screenplays. Use a unique ID of 1–64 letters, digits, hyphens, or underscores for each draft. Paths can be absolute or relative to the manifest. Clients use these IDs to select drafts.

```json
{
  "screenplays": [
    {"id": "signal-current", "path": "drafts/signal.scrupulous"},
    {"id": "signal-earlier", "path": "drafts/signal-earlier.scrupulous", "source_url": "https://example.com/review/signal-earlier"}
  ]
}
```

Replace the single screenplay argument in your launch command or desktop configuration with `--library /absolute/path/to/library.json`. Restart the server when the manifest changes. Clients may need to refresh the connector to discover newly enabled tools.

### ChatGPT citations

Set `source_url` to a stable HTTPS link your readers can open for that version of the screenplay. When at least one draft has a source URL, the connector offers the standard `search` and `fetch` tools for compatible ChatGPT research and company knowledge workflows. The returned text is the full matching scene and the citation points to the configured draft URL. Drafts without a source URL are still searchable with `screenplay_search`. For a read-only connector, launch without `--revision-dir`. [ChatGPT search and fetch specifications](https://developers.openai.com/api/docs/mcp#search-tool)

## Browse drafts inside a chat

Ask Claude or ChatGPT to open the Scrupulous screenplay browser. In a host that supports MCP Apps, `screenplay_browse` opens an interactive scene list and reader. Select a draft, search its scenes, and open the notes attached to a paragraph. In hosts that support sharing the selection, **Use in chat** tells the assistant which scene to use in the next turn. The browser is read-only. In tool-only clients, the same MCP call returns the configured draft IDs. [Claude interactive connectors](https://support.claude.com/en/articles/13454812-use-interactive-connectors-in-claude) · [ChatGPT MCP Apps](https://developers.openai.com/plugins/build/chatgpt-ui)

## Explore and revise a screenplay

| Tool | Use |
| --- | --- |
| `screenplay_list` | Find configured draft IDs, titles, and availability. |
| `screenplay_browse` | Open the interactive draft and scene browser in an MCP Apps host. |
| `screenplay_search` | Search scene headings, synopses, action, and dialogue. Use up to 12 keywords and optionally select a draft. Each matching scene contains all the search terms. |
| `screenplay_authoring_schema` | Retrieve the draft, story plan, scene plan, and revision JSON contracts. |
| `screenplay_analyze` | Read structural totals or paginated scene, character, and issue reports. |
| `screenplay_preview_create` | Validate a new screenplay and optional Story Embryo. Available with an output directory. |
| `screenplay_save_create` | Save the exact previewed new screenplay to the configured directory. |
| `screenplay_metadata` | Get title, author, document counts, current Story Embryo, and source version hash. |
| `screenplay_paragraphs` | Read or find exact paragraphs by scene, ID, kind or literal text, including text outside scene headings. |
| `screenplay_dialogue` | Retrieve a character’s dialogue with cue, parenthetical, scene and paragraph IDs. |
| `screenplay_notes` | Page through feedback, filtering by scene or resolved status. |
| `screenplay_beats` | Read linked and unlinked story beat cards. |
| `screenplay_production` | Get cast, location, production properties, and tagged items for each scene. |
| `screenplay_schedule` | Get the saved shooting schedule and breaks. |
| `screenplay_pages` | Read actual printed page labels, text lines, and source paragraph IDs. |
| `screenplay_outline` | Read scene summaries and heading IDs. |
| `screenplay_scene` | Read typed paragraphs and paragraph IDs for one scene. Set `include_notes` to `true` to read the notes and note IDs attached to those paragraphs. |
| `screenplay_review_revision` | Inspect paginated before and after records for a proposal without writing files. |
| `screenplay_diff` | Inspect changes between related drafts sharing native IDs. |
| `screenplay_export` | Export a version-checked copy into the configured revision directory. |
| `screenplay_compare` | Compare two configured drafts and get counts and scene IDs for additions, removals, edits, and changes in relative order. |
| `screenplay_story_plan` | Get the outline and the eight-point Story Embryo template. |
| `screenplay_scene_plan` | Read scene notes, linked beats, nearby scenes, and the planning template. The draft needs a saved Story Embryo first. |
| `screenplay_preview_revision` | Validate proposed paragraph edits, notes, and plans. Returns a change summary and a preview ID. |
| `screenplay_save_revision` | Save the exact previewed proposal as a separate native `.scrupulous` copy when revision saving is enabled. |

Omit `screenplay_id` when reading or editing the only configured draft. For large outlines or scenes, pass `"page": {"offset": 0, "limit": 25}` and continue at `next_offset` until it is `null`. Searches support the same page argument and return 20 hits by default. The new context lists default to 50 items per page, except printed pages, which default to five. All paginated context reports include `total_items`, `offset`, and `next_offset`.

For draft comparison, specify `before` and `after` using IDs from `screenplay_list`. By default, headings are matched without regard to case or spacing, and repeated headings are paired in occurrence order. Set `match_by` to `id` when the drafts share stable Scrupulous heading IDs and you want renamed scenes to match. The summary covers both drafts and `page` limits the returned changes. The `document_changes` list flags changed title-page information, story plans, notes, beats, tags, production properties, schedules and revision sets even when the scene text is unchanged. Clients that expose MCP prompts can also start from **Review a screenplay scene** or **Review changes between drafts**.

For revision saving, start the server with `--revision-dir /absolute/path/to/existing/revisions`. A proposal can contain up to 30 `commands`, a completed `story_plan`, a `scene_draft`, or a completed `scene_plan`. Use `set_text`, `set_kind`, `insert`, `delete`, `move_scene`, `scene_meta`, `dual_dialogue`, `add_note`, `update_note`, `delete_note`, `add_tag`, `delete_tag`, `set_production`, `set_schedule`, `add_beat`, `update_beat`, `delete_beat`, `split`, `merge_previous`, and `edit_scene_number` with the existing CLI command fields. The revision schema describes each command. A scene move uses heading IDs and `before: null` to move to the end. `set_production` replaces the entire scene’s saved properties, and `set_schedule` replaces the entire schedule. Preserve existing values that should remain. `update_beat` accepts the complete beat card returned by `screenplay_beats`. Split offsets count Unicode scalars. The proposal applies commands first, followed by the story plan, scene draft, and scene plan. [Command fields](commands.md) · [Planning templates](ai-authoring.md#plan-the-story-before-drafting-scenes)

Ask Claude or ChatGPT to preview the proposed changes for review. To save, the client submits the same proposal with the returned `preview_id`. If the saved draft or proposal changes, create a fresh preview. Pass the `source_version` from a recent context response to `screenplay_preview_revision` to detect edits made since reading the draft. A successful save returns the filename in your revision directory and a `saved_screenplay_id` for the new copy. Use that ID in `screenplay_list`, context, comparison, and revision tools during the same server process. Open the copy in Studio or add its filename to the manifest for subsequent server sessions. The source draft remains intact.

## Create a new screenplay

Start with an existing draft or use an empty library when developing a screenplay from a premise. The output directory must already exist.

```sh
scrupulous-studio-cli mcp stdio --empty --revision-dir /absolute/path/to/revisions
```

Ask the assistant to develop the eight-point Story Embryo and call `screenplay_authoring_schema` for the contracts. Call `screenplay_preview_create` with `draft` and, when available, `story_plan`. The draft may be Fountain text, Scruple JSON Lines text, or a structured JSON object. `format` accepts `auto`, `fountain`, `scruple`, or `json`. A draft may contain up to 128 KiB of UTF-8 data.

For example, this is a structured draft argument.

```json
{
  "draft": {
    "title": "The Signal",
    "paragraphs": [
      {"kind": "SceneHeading", "text": "INT. STATION - NIGHT"},
      {"kind": "Action", "text": "The receiver crackles."},
      {"kind": "Character", "text": "MAYA"},
      {"kind": "Dialogue", "text": "Who is there?"}
    ]
  }
}
```

After the user reviews the preview, submit the same arguments and `preview_id` to `screenplay_save_create`. The returned filename is relative to the configured output directory. The response also includes a `saved_screenplay_id`, so the assistant can immediately analyze or revise the saved copy, even when the server started with `--empty`. The session registers only copies it successfully saved. Add a saved filename to the library manifest to make it available after a restart. New files never overwrite a different file with the same name.

## Draft and revise scenes

Use `screenplay_preview_revision` with a `proposal.scene_draft` to insert or replace screenplay text. A saved Story Embryo is required. The following example replaces the body of scene heading 1 with typed paragraphs.

```json
{
  "proposal": {
    "scene_draft": {
      "mode": "replace_body",
      "scene_id": 1,
      "format": "json",
      "draft": {
        "paragraphs": [
          {"kind": "Action", "text": "The receiver crackles."},
          {"kind": "Character", "text": "MAYA"},
          {"kind": "Dialogue", "text": "Who is there?"}
        ]
      }
    }
  }
}
```

Use `append_scene` to add a complete scene at the end, or `insert_after` with a heading ID to insert one after that scene. Both require one heading followed by body text. Use `append_body` or `replace_body` with a heading ID for body-only text. Scene drafts can also be Fountain or Scruple strings. Omit title-page fields, notes, and outline sections from scene drafts.

Replacing a body keeps the heading ID and creates new paragraph IDs. Attached notes and tags are reanchored to the heading. Review the preview before saving with `screenplay_save_revision`. Use targeted `set_text` commands when preserving individual paragraph IDs matters.

## Analyze a screenplay

Call `screenplay_analyze` with `section` set to `summary`, `scenes`, `characters`, or `issues`. The default is `summary`. For detailed sections, pass a page such as `{"offset": 0, "limit": 25}` and follow `next_offset`. Scene and paragraph IDs link findings to `screenplay_scene`.

Reports include action and dialogue word counts, speeches, character appearances and locations, missing synopses and mappings, and structural issues such as orphan dialogue and cues without dialogue. Counts use whitespace-separated words. Omitted scenes are counted separately and excluded from character, location, action, and dialogue totals. The report does not estimate printed pages or judge dramatic quality. Ask the assistant to read relevant scenes before drawing story conclusions.

MCP prompts include **Create a screenplay**, **Draft a scene**, and **Review story structure** when the corresponding workflow is available.

## Retrieve focused context

Use the following argument objects with their corresponding tool. Include `screenplay_id` when multiple drafts are available.

| Tool | Example arguments |
| --- | --- |
| `screenplay_paragraphs` | `{"kind":"Action","query":"receiver","page":{"limit":10}}` |
| `screenplay_paragraphs` | `{"paragraph_id":42,"text_page":{"offset":0,"limit":4000}}` |
| `screenplay_dialogue` | `{"character":"MAYA","page":{"limit":25}}` |
| `screenplay_notes` | `{"resolved":false,"page":{"limit":25}}` |
| `screenplay_beats` | `{"scene_id":12}` |
| `screenplay_production` | `{"scene_id":12}` |
| `screenplay_schedule` | `{"page":{"offset":0,"limit":20}}` |
| `screenplay_pages` | `{"page":{"offset":9,"limit":2}}` |

Paragraph searches are case-insensitive literal substring searches in paragraph text. They include omitted scenes and material before the first scene. Dialogue filters normalize character cue extensions like `(V.O.)`. By default dialogue excludes omitted scenes; set `include_omitted` to `true` to include them. Orphan dialogue has a null character and cue ID. Notes and production tags link back to paragraph IDs, and beat cards may have no linked scene. Production properties are null when unset.

The `text_page` option reads a substring of one paragraph using zero-based Unicode scalar offsets, with `next_text_offset` indicating where to continue. This allows unusually long paragraphs to be retrieved within the MCP response limit. A page offset in `screenplay_pages` is the physical page index starting at zero, which can differ from the printed label due to title pages, page locking, or custom numbering. Generated continuation lines are marked separately from source text.

The context tools return `source_version`, a SHA-256 identifier of the saved file contents. When collecting multiple pages, check that the version is consistent. If the draft has changed, refresh the relevant pages before proposing edits.

Clients that expose prompts can also choose **Review character voice**, **Triage screenplay feedback**, or **Review production readiness**.

## Discover and call MCP tools from the terminal

Claude Code, ChatGPT-powered agents with shell access, and other CLI clients can inspect the same tools without starting an MCP transport. List the exact available tool names, argument schemas and annotations for your configuration:

```sh
scrupulous-studio-cli mcp tools draft.scrupulous
scrupulous-studio-cli mcp tools --library library.json --revision-dir revisions
```

Run any available tool locally, using a JSON argument file or stdin. The response is JSON on stdout and errors produce a nonzero exit status.

```sh
printf '%s\n' '{"section":"characters","page":{"limit":10}}' | \
  scrupulous-studio-cli mcp call screenplay_analyze - draft.scrupulous
printf '%s\n' '{"character":"MAYA"}' | \
  scrupulous-studio-cli mcp call screenplay_dialogue - draft.scrupulous
```

The same commands support `--library`, `--empty`, and `--revision-dir` as applicable. A standalone invocation ends when the tool finishes, so use its returned filename as the input to another CLI invocation. Session copy IDs are available inside running MCP servers. Local calls can return larger results than the MCP transport's response limit.

## Review and export a draft

Pass the same `proposal`, `screenplay_id`, and optional `source_version` to `screenplay_review_revision` and `screenplay_preview_revision`. The review tool accepts `page` so you can inspect changes beyond the preview's first 12 examples. The preview supplies the token for saving. To compare the saved copy with its source, call `screenplay_diff` with `before` and `after` draft IDs and an optional `page`.

Each change includes a kind and before and after values. A null side indicates insertion or removal. Paragraphs, notes, beats, tags, scene mappings and production properties use stable IDs. Schedule rows and scene order use zero-based positions. The Story Embryo is a single record. Use `screenplay_compare` for heading-based matching across independent imports and document-level changes such as title-page edits.

When the user requests an export, read `screenplay_metadata` and pass its `source_version` with `format` and the draft ID to `screenplay_export`. Choose `pdf`, `docx`, `fdx`, `fountain`, `scrupule` or `txt`. The server requires `--revision-dir` and returns a relative filename, byte count and SHA-256 digest. The file lives on the server. A changed source requires a fresh version. Exported files remain outside the session draft list.
