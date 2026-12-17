# Connect Scrupulous to Claude and ChatGPT

The Scrupulous Studio CLI serves explicitly configured `.scrupulous` screenplays through MCP. A connected client can analyze story structure, browse and search scenes, compare drafts, read planning material, and preview revisions against the latest saved draft. Creating and saving copies is opt-in.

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
| `screenplay_outline` | Read scene summaries and heading IDs. |
| `screenplay_scene` | Read typed paragraphs and paragraph IDs for one scene. Set `include_notes` to `true` to read the notes and note IDs attached to those paragraphs. |
| `screenplay_compare` | Compare two configured drafts and get counts and scene IDs for additions, removals, edits, and changes in relative order. |
| `screenplay_story_plan` | Get the outline and the eight-point Story Embryo template. |
| `screenplay_scene_plan` | Read scene notes, linked beats, nearby scenes, and the planning template. The draft needs a saved Story Embryo first. |
| `screenplay_preview_revision` | Validate proposed paragraph edits, notes, and plans. Returns a change summary and a preview ID. |
| `screenplay_save_revision` | Save the exact previewed proposal as a separate native `.scrupulous` copy when revision saving is enabled. |

Omit `screenplay_id` when reading or editing the only configured draft. For large outlines or scenes, pass `"page": {"offset": 0, "limit": 25}` and continue at `next_offset` until it is `null`. Searches support the same page argument and return 20 hits by default.

For draft comparison, specify `before` and `after` using IDs from `screenplay_list`. By default, headings are matched without regard to case or spacing, and repeated headings are paired in occurrence order. Set `match_by` to `id` when the drafts share stable Scrupulous heading IDs and you want renamed scenes to match. The summary covers both drafts and `page` limits the returned changes. Clients that expose MCP prompts can also start from **Review a screenplay scene** or **Review changes between drafts**.

For revision saving, start the server with `--revision-dir /absolute/path/to/existing/revisions`. A proposal can contain up to 30 `commands`, a completed `story_plan`, a `scene_draft`, or a completed `scene_plan`. Use `set_text`, `set_kind`, `insert`, `delete`, `add_note`, and `update_note` with the existing CLI command fields. The proposal applies commands first, followed by the story plan, scene draft, and scene plan. [Command fields](commands.md) · [Planning templates](ai-authoring.md#plan-the-story-before-drafting-scenes)

Ask Claude or ChatGPT to preview the proposed changes for review. To save, the client submits the same proposal with the returned `preview_id`. If the saved draft or proposal changes, create a fresh preview. A successful save returns the filename in your revision directory and leaves the source draft intact. Open the copy in Studio, or add it to the manifest to continue through MCP.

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

After the user reviews the preview, submit the same arguments and `preview_id` to `screenplay_save_create`. The returned filename is relative to the configured output directory. Add the saved file to the library manifest and restart the server to analyze or revise it. New files never overwrite a different file with the same name.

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
