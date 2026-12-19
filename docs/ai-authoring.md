# AI screenplay authoring with the CLI

The `screenplay` commands provide a text interface for agents that need to create or revise native `.scrupulous` screenplays. Agents can write Fountain, Scruple, or structured JSON with explicit screenplay element types. Scrupulous validates the result and writes the native compressed document.

Claude and ChatGPT can also search saved drafts, read scenes and planning context, and prepare reviewed revision copies through the CLI's MCP server. [MCP setup guide](mcp.md)

## Write or revise with Scruple

Use **Scruple Modern Screenplay (`.scrupule`)** when a model should receive or return screenplay text with explicit paragraph types and no layout-based parsing. Scruple v1 uses JSON Lines: a version header followed by one object per paragraph. Its records do not depend on blank lines, indentation, or Fountain dialogue layout. See the [complete Scruple format guide](scruple.md) for the schema, element list, metadata, examples, and preservation limits.

The AI-Assisted Workstation uses Scruple v1 JSON Lines for Compose drafts, revisions, and screenplay excerpts. Chat can insert a complete Scruple scene from a plain or fenced reply. For generated output, start with the exact one-line header `{"format":"Scruple","version":1}`. Put exactly one complete JSON object on each physical line and use `kind` and `text` for every paragraph. Do not put `title_page` in scene output, and leave out fences, notes, commentary, and outline text.

For a new scene, begin with one `SceneHeading` record and then add typed body records. Put the scene number and synopsis on that heading when they are needed. Keep speaker cues and spoken words in separate `Character` and `Dialogue` records, and use a new `Action` record for each visual beat or cut. For a body-only revision, repeat the header and return only the revised body records; keep the existing heading out of the response. The workstation uses a short excerpt from the bundled screenplay as a formatting reference: [Turning Over a New Leaf](../assets/samples/turning-over-a-new-leaf.scrupule).

Convert between Scruple interchange and the native document. Scruple can also be selected explicitly when writing, inspecting, retrieving a scene, or appending a scene:

```sh
scrupulous-studio-cli convert draft.scrupulous draft.scrupule
scrupulous-studio-cli convert draft.scrupule revised.scrupulous
scrupulous-studio-cli screenplay write revised.scrupulous draft.scrupule --format scruple
scrupulous-studio-cli screenplay inspect revised.scrupulous --format scruple
scrupulous-studio-cli screenplay scene revised.scrupulous 8 --format scruple
```

`screenplay write` can read a Scruple file by extension or with `--format scruple`; its input may be omitted or set to `-` to read stdin. Use `screenplay append` to add a Scruple scene to an existing native screenplay. Append keeps the existing document's title page and paragraph IDs, assigns new IDs to the new records, validates the combined screenplay, and writes only after validation succeeds. As with other append formats, the screenplay must already have all eight Story Embryo points applied. The [Scruple guide](scruple.md#use-scruple-with-scrupulous) has more conversion examples.

## Write a screenplay

Fountain is the quickest option when the draft is already screenplay-formatted text:

```sh
cat > draft.fountain <<'EOF'
Title: The Signal
Credit: Written by
Author: A. Writer

INT. RADIO STATION - NIGHT

Rain ticks against the glass. MAYA watches the dead signal meter.

MAYA
It stopped three minutes ago.

The meter jumps. A voice comes through the static.

VOICE (V.O.)
You have to leave now.
EOF

scrupulous-studio-cli screenplay write draft.scrupulous draft.fountain
```

The input filename is optional; omitted input or `-` reads stdin. Format detection recognizes Scruple's header, treats another JSON object as structured JSON, and reads other input as Fountain. Set `--format fountain`, `--format scruple`, or `--format json` to force a format. The output must end in `.scrupulous`.

Structured JSON is useful when the model already represents a scene as typed paragraphs:

```json
{
  "title": "The Signal",
  "author": "A. Writer",
  "credit": "Written by",
  "paragraphs": [
    {"kind": "SceneHeading", "text": "INT. RADIO STATION - NIGHT"},
    {"kind": "Action", "text": "Rain ticks against the glass. MAYA watches the dead signal meter."},
    {"kind": "Character", "text": "MAYA"},
    {"kind": "Dialogue", "text": "It stopped three minutes ago."},
    {"kind": "Action", "text": "The meter jumps. A voice comes through the static."},
    {"kind": "Character", "text": "VOICE (V.O.)"},
    {"kind": "Dialogue", "text": "You have to leave now."}
  ]
}
```

Pipe JSON directly or save it and pass its path:

```sh
scrupulous-studio-cli screenplay write draft.scrupulous draft.json --format json
```

Use `scrupulous-studio-cli screenplay schema` to retrieve the complete JSON Schema. Each paragraph requires `kind` and `text`. Kinds use the Scrupulous enum names such as `SceneHeading`, `Action`, `Character`, `Dialogue`, `Parenthetical`, and `Transition`. Optional paragraph fields are `style`, `scene_number`, `synopsis`, `omitted`, and `dual`. Optional top-level title-page fields are `title`, `author`, `credit`, `source`, `draft_date`, `contact`, and `include_title_page`. Unknown JSON fields and invalid documents are rejected before the output is written.

## Inspect and revise

Inspect returns the full ordered body, paragraph IDs, formatting, scene metadata, character counts, and word count as JSON:

```sh
scrupulous-studio-cli screenplay inspect draft.scrupulous
```

Use those IDs with the existing JSONL command interface to make targeted edits. Every command in a batch is validated, and the output is written only if the full batch succeeds:

```sh
cat > edits.jsonl <<'EOF'
{"command":"set_text","id":4,"text":"MAYA checks the clock: 11:47 PM."}
{"command":"scene_meta","id":1,"synopsis":"Maya hears a warning over the abandoned station's receiver."}
EOF
scrupulous-studio-cli run draft.scrupulous revised.scrupulous edits.jsonl
scrupulous-studio-cli validate revised.scrupulous
```

For a text-only review, use `scrupulous-studio-cli screenplay inspect draft.scrupulous --format fountain` or `--format scruple`. The general editing command list and Unicode offset rules are in [commands.md](commands.md).

## Plan the story before drafting scenes

Every story planned through the AI authoring workflow starts with all eight points of Dan Harmon's Story Embryos structure. `screenplay story-plan` gives the model the screenplay outline and any existing embryo, and requires a complete response. The eighth point may return the protagonist to the same place literally or thematically; the response must still explain how they have changed.

The eight required points are:

1. **Zone of comfort:** identify the protagonist and their familiar starting situation.
2. **Want:** state what they want.
3. **Unfamiliar situation:** describe what takes them out of their familiar world.
4. **Adaptation:** explain how they adapt to the new situation.
5. **Get what they wanted:** state how they attain the goal.
6. **Heavy price:** name the meaningful cost of getting it.
7. **Return:** describe how they return to their familiar situation, literally or thematically.
8. **Having changed:** state how the protagonist is different at the end.

Retrieve the JSON contract and context, then save the model's completed `response_template` as `story-plan.json` and apply it:

```sh
scrupulous-studio-cli screenplay story-plan-schema
scrupulous-studio-cli screenplay story-plan draft.scrupulous > story-plan-request.json
scrupulous-studio-cli screenplay apply-story-plan draft.scrupulous draft.scrupulous story-plan.json
```

`apply-story-plan` rejects any missing or blank point and stores the completed arc with the screenplay. The story plan is included in `screenplay inspect` and `screenplay outline` JSON. Scene planning is only available after the story embryo has been applied.

## Draft in scene-sized chunks

After applying the complete Story Embryo above, append a new scene or sequence from Fountain, Scruple, or structured JSON. The command assigns fresh paragraph IDs, keeps existing paragraph IDs and document metadata, validates the combined screenplay, and writes the result atomically. The top-level title-page fields in an appended JSON or Scruple draft are ignored; the existing document's title page stays attached. Append rejects screenplays without all eight applied story points.

```sh
cat > next-scene.fountain <<'EOF'
INT. TRANSMITTER ROOM - NIGHT

Maya yanks open the cabinet. Dust spills over her hands. A second voice answers from inside the wall.

MAYA
Who else is on this line?

VOICE (O.S.)
The person who called you.
EOF

scrupulous-studio-cli screenplay append draft.scrupulous draft.scrupulous next-scene.fountain
```

Omitting `DRAFT` or passing `-` reads the new chunk from stdin. Append can write to a separate output path or back to the input path. Existing IDs stay the same; new paragraphs receive new IDs.

## Retrieve only the context you need

Use `outline` to get compact scene summaries and heading IDs without loading every paragraph. Use `scene` to fetch one scene by its heading paragraph ID, which you can get from the outline. Both commands default to JSON; outline also supports a readable text view, and scene supports Fountain or Scruple fragments.

```sh
scrupulous-studio-cli screenplay outline draft.scrupulous
scrupulous-studio-cli screenplay scene draft.scrupulous 8
scrupulous-studio-cli screenplay scene draft.scrupulous 8 --format fountain
scrupulous-studio-cli screenplay scene draft.scrupulous 8 --format scruple
```

The outline includes scene numbers, headings, synopses, characters, omitted status, and word counts. Scene JSON includes paragraph IDs and formatting, so an agent can target an edit without sending the full screenplay back into context.

## Query focused writing and production context

The following commands expose the same JSON reports as MCP. They accept a native screenplay or a Fountain, Scruple, or Final Draft file. Omit the argument file to use the default view, use a JSON file, or pass `-` to read the argument object from stdin.

```sh
scrupulous-studio-cli screenplay metadata draft.scrupulous
printf '%s\n' '{"kind":"Dialogue","query":"signal","page":{"limit":10}}' | \
  scrupulous-studio-cli screenplay paragraphs draft.scrupulous -
printf '%s\n' '{"character":"MAYA"}' | \
  scrupulous-studio-cli screenplay dialogue draft.scrupulous -
printf '%s\n' '{"resolved":false}' | \
  scrupulous-studio-cli screenplay notes draft.scrupulous -
scrupulous-studio-cli screenplay beats draft.scrupulous
scrupulous-studio-cli screenplay production draft.scrupulous
scrupulous-studio-cli screenplay schedule draft.scrupulous
scrupulous-studio-cli screenplay pages draft.scrupulous
```

For shell use, you can supply filters directly in place of the JSON argument file.

```sh
scrupulous-studio-cli screenplay paragraphs draft.fountain --kind Action --query receiver --limit 10
scrupulous-studio-cli screenplay dialogue draft.fdx --character MAYA --include-omitted
scrupulous-studio-cli screenplay notes draft.scrupulous --resolved false --scene-id 12
scrupulous-studio-cli screenplay paragraphs draft.scrupulous --paragraph-id 42 --text-offset 4000 --text-limit 2000
scrupulous-studio-cli screenplay pages draft.scrupulous --offset 9 --limit 2
```

The context commands return `source_version` and stable paragraph or scene IDs where applicable. Follow `next_offset` to retrieve subsequent pages. `screenplay paragraphs` also supports `paragraph_id`, `scene_id`, and `text_page` for individual long paragraphs. `screenplay dialogue` supports `scene_id` and `include_omitted`. `screenplay notes` and `screenplay beats` can filter by `scene_id`. Printed pages use the same layout engine as Studio.

The full set of tool argument contracts is available with `scrupulous-studio-cli mcp tools draft.scrupulous`. Use `mcp call TOOL ARGUMENTS.json|- INPUT` to invoke an MCP tool directly from the terminal. [Tool reference and examples](mcp.md#retrieve-focused-context)

## Plan before drafting a scene

After applying the story-level embryo, ask for a scene plan before asking the model to write screenplay paragraphs. `screenplay plan` gives the model the required Story Embryo, the target scene, its current text and notes, the preceding and following scenes, existing Scene Mapping answers, production details, and linked beats. It also instructs the model to return a plan only and keep the scene consistent with the full story arc. The JSON Schema is available independently with `screenplay plan-schema`.

The response combines Scrupulous's Scene Mapping with a causal three-act scene arc:

- **Scene Mapping:** `intention` (the immediate playable objective), `obstacle` (active resistance), and `reaction` (the consequential choice after they collide).
- **Act I:** `entry` (starting state and pressure), `first_move` (initial tactic), and `turn` (why that tactic is no longer enough).
- **Act II:** `tactic` (the changed approach), `complication` (specific escalation or cost), and `turn` (the reversal that forces a choice).
- **Act III:** `climax` (decisive action), `outcome` (what changes), and `exit_state` (the situation or hook that carries into the next beat).

These are causal planning answers, not three equal-length sections of screenplay. Keep them concise, specific, and playable. The plan also has a one-sentence `synopsis` for the scene card.

```sh
scrupulous-studio-cli screenplay outline draft.scrupulous
scrupulous-studio-cli screenplay plan draft.scrupulous 8 > scene-plan-request.json
```

Have the model answer the `response_template` in that request, then save only the returned plan object as `scene-plan.json`. Apply it to the screenplay:

```sh
scrupulous-studio-cli screenplay apply-plan draft.scrupulous draft.scrupulous scene-plan.json
scrupulous-studio-cli screenplay scene draft.scrupulous 8
```

`apply-plan` requires every planning answer, verifies that `scene_id` still identifies a Scene Heading, updates the heading's synopsis and mapping, and preserves its existing board position and other document metadata. Planning data is stored in the native `.scrupulous` file. After the plan is reviewed, draft the scene and append its Fountain or JSON paragraphs as described above.

## Analyze structure and use revision proposals

The CLI and MCP server share the same layout-independent report. Use the summary for totals and page through detailed sections as needed.

```sh
scrupulous-studio-cli screenplay search draft.scrupulous "radio signal" --limit 25
scrupulous-studio-cli screenplay compare baseline.scrupulous revised.scrupulous --match-by id
scrupulous-studio-cli screenplay analyze draft.scrupulous
scrupulous-studio-cli screenplay analyze draft.scrupulous --section scenes --offset 0 --limit 25
scrupulous-studio-cli screenplay analyze draft.scrupulous --section characters
scrupulous-studio-cli screenplay analyze draft.scrupulous --section issues
```

Search and comparison also accept `--offset` and `--limit`. Comparison matches normalized headings by default. Use `--match-by id` for drafts sharing stable heading IDs. Detailed output includes `next_offset` until the section is exhausted. The report counts whitespace-delimited words and identifies structural issues with stable scene and paragraph IDs. Omitted scenes are listed but excluded from action, dialogue, character, and location totals. Use scene text and planning material to interpret the findings.

Retrieve the revision contract with `screenplay revision-schema`. A proposal can combine targeted commands, a Story Embryo, a scene draft, and a scene plan. The operations run in that order. Scene drafting requires a complete Story Embryo.

```json
{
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
```

Save the proposal as `proposal.json`, then preview and apply it. The CLI applies the current input and proposal on each invocation. Keep both unchanged between preview and apply.

```sh
scrupulous-studio-cli screenplay preview-revision draft.scrupulous proposal.json
scrupulous-studio-cli screenplay apply-revision draft.scrupulous revised.scrupulous proposal.json
```

Scene draft modes are `append_scene`, `insert_after`, `append_body`, and `replace_body`. All except `append_scene` require a heading ID. Complete scenes contain one heading and body. Body drafts contain no heading. Scene drafts accept Fountain, Scruple, or structured JSON up to 128 KiB. Replacing a body preserves its heading ID and reanchors attached notes and tags to that heading. Use `set_text` to preserve individual paragraph IDs.

For Claude and ChatGPT setup, new screenplay creation, and reviewed saves, see the [MCP guide](mcp.md).
