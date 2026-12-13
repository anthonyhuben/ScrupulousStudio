# Scruple Modern Screenplay (.scrupule)

Scruple is a compact, explicit screenplay interchange format for writing tools and language models, including local models with limited context windows. A Scruple file is UTF-8 JSON Lines: one header record, followed by one JSON record for each screenplay paragraph.

Unlike Fountain, Scruple does not use blank lines, indentation, capitalization, or line layout to infer whether text is action, dialogue, or another element. Every body record states its element type. Physical line breaks separate JSON records; line breaks inside paragraph text are JSON-escaped data. This makes the file easy to stream, split into records, and validate while preserving screenplay structure.

Scruple complements the native `.scrupulous` document. Use it to exchange editable screenplay text with an AI model or another tool. Use the native format when you need the complete Scrupulous document and its app-specific data.

## Smallest complete example

```scruple
{"format":"Scruple","version":1}
{"kind":"SceneHeading","text":"INT. RADIO STATION - NIGHT"}
{"kind":"Action","text":"Rain ticks against the glass."}
{"kind":"Character","text":"MAYA"}
{"kind":"Dialogue","text":"The meter reads \"zero.\""}
```

This contains a format header and four screenplay paragraphs. Each non-empty line is one complete JSON object. The backslash before the quote in the final dialogue record is JSON escaping; the screenplay text contains ordinary quotation marks.

## File structure

### Header

The first non-empty line is the header:

```json
{"format":"Scruple","version":1}
```

`format` must be exactly `"Scruple"` and the only supported version is the integer `1`. Version 1 may include a `title_page` object with any of these string fields:

| Field | Purpose |
|---|---|
| `title` | Script title |
| `credit` | Credit line, such as “Written by” |
| `author` | Writer name |
| `source` | Source or adaptation credit |
| `contact` | Contact information |
| `draft_date` | Draft date as display text |

For example:

```scruple
{"format":"Scruple","version":1,"title_page":{"title":"The Signal","credit":"Written by","author":"A. Writer","draft_date":"December 2026"}}
{"kind":"SceneHeading","text":"INT. RADIO STATION - NIGHT"}
{"kind":"Action","text":"Rain ticks against the glass."}
```

Omitting `title_page` means the document has no title page. The title-page object carries text only; it does not store page layout, formatting, or images.

### Paragraph records

Each screenplay paragraph is one JSON object on one physical line. Two fields are required:

| Field | Type | Meaning |
|---|---|---|
| `kind` | string | The exact screenplay element name |
| `text` | string | The paragraph's text |

Use the listed keys exactly. The element name is a value of `kind`, not a JSON key. Header, title-page, and paragraph record objects reject unknown fields so spelling mistakes do not silently become lost data.

The body records stay in screenplay order. A valid screenplay has at least one body paragraph. Scrupulous assigns fresh paragraph IDs when it imports a file; Scruple v1 has no stable paragraph-ID field.

### Supported element names

| `kind` | Use |
|---|---|
| `SceneHeading` | A scene heading or slugline |
| `Action` | Visible or audible action and description |
| `Character` | A speaker cue |
| `Dialogue` | Spoken dialogue |
| `Parenthetical` | A brief delivery direction associated with dialogue |
| `Transition` | A transition such as CUT TO: or FADE OUT. |
| `Shot` | A shot or camera-view heading |
| `General` | A general screenplay paragraph without a more specific role |
| `Centered` | Text positioned as a centered paragraph |
| `Lyrics` | Song lyrics |
| `Section` | An outline or section marker; it is not printed as screenplay body text |
| `Synopsis` | A synopsis paragraph; it is not printed as screenplay body text |
| `PageBreak` | An explicit page break; it is not printed as screenplay body text |

The spelling and capitalization are case-sensitive. For example, write `"SceneHeading"`, not `"scene_heading"` or `"scene"`.

## Optional paragraph fields

Include optional fields only when they carry information:

| Field | Type | Meaning and convention |
|---|---|---|
| `scene_number` | string | Scene number or label, such as `"41"` or `"41A"`. Put it on the matching `SceneHeading` record; keep the heading text itself as the slugline. |
| `synopsis` | string | A short scene summary. Put it on the matching `SceneHeading` record. |
| `omitted` | boolean | Marks a paragraph or scene as omitted when `true`. Omit it or use `false` for ordinary content. |
| `dual` | boolean | Marks a Character cue as the second side of a dual-dialogue block when `true`. |
| `style` | object | Whole-paragraph text styling, described below. |

Scene numbers are metadata, not a replacement for scene-heading text. Scrupulous may also assign internal paragraph IDs after import, but those IDs are not written to Scruple.

### Paragraph style

The optional `style` object supports paragraph-level booleans:

```json
{
  "bold": true,
  "italic": false,
  "underline": false,
  "strikethrough": false,
  "highlight": false
}
```

All five fields are optional and default to `false` when a style object is supplied. For example, `{"style":{"italic":true}}` sets italic only. Omit `style` to use Scrupulous's default style for that element; Scene Heading paragraphs use the app's default bold style. Keep to these five style keys; additional style properties are outside v1 and are not preserved.

Scruple v1 styles the whole paragraph. It cannot represent mixed styling within one paragraph, revision ranges, deletion marks, or other inline formatting boundaries.

## Example with scene metadata and escaped text

```scruple
{"format":"Scruple","version":1}
{"kind":"SceneHeading","text":"INT. RADIO STATION - NIGHT","scene_number":"41","synopsis":"Maya discovers the station is receiving a signal from inside the building."}
{"kind":"Action","text":"Rain ticks against the glass.\nMaya watches the dead signal meter."}
{"kind":"Character","text":"MAYA"}
{"kind":"Parenthetical","text":"into the mic"}
{"kind":"Dialogue","text":"The meter reads \"zero.\""}
```

The `\n` sequence represents a line break inside the Action paragraph. It does not start another JSONL record. To create a separate paragraph, add another JSON object on the next physical line.

## Line and JSON rules

- Encode files as UTF-8. Scrupulous writes compact JSON and ends the file with a newline.
- Put the header first, then one complete paragraph object per physical line.
- JSON whitespace between keys and values is allowed. Blank physical lines between records are ignored, but are unnecessary in compact files.
- Use standard JSON escaping for quotation marks, backslashes, and control characters. A paragraph can contain a logical line break as `\n`, but never put a raw physical newline inside a JSON object.
- Do not add comments, trailing commas, unescaped control characters, or backslash line continuations. These are not valid JSON.
- Keep body records in screenplay order. Do not rely on blank lines or indentation to separate Action, Character, Parenthetical, and Dialogue.
- Do not add custom header, title-page, record, or style fields. These are outside the documented v1 schema and are not preserved.

The importer accepts a complete Markdown-fenced Scruple response with a recognized opening label (`scruple`, `scrupule`, `jsonl`, `json`, or no label). A file on disk should contain the raw JSON Lines without Markdown fences.

## AI authoring conventions

The format itself allows any valid sequence of supported element records. For a clean screenplay draft, give each paragraph the role it actually plays:

- Start each new scene with a `SceneHeading` record. Put the slugline in `text`.
- Write visual action in `Action` records, speaker cues in `Character` records, and spoken words in `Dialogue` records. Keep a cue separate from its dialogue.
- Use `Parenthetical` for a short delivery direction, not for physical action.
- Start a new `Action` record when the visual beat or shot changes. This keeps edits and model output easier to target.
- Store an existing or requested scene number in `scene_number` on the heading. Use a string so labels such as `"41A"` remain valid.
- Store a scene summary in `synopsis` on the heading when one is requested.
- Include `omitted`, `dual`, or `style` only when the screenplay needs them.
- Return only the requested Scruple records when a tool asks for Scruple output. Do not add prose explanations around the records.

The AI-Assisted Workstation asks the model for the exact v1 header, no title-page data, one JSON object per physical line, and no Markdown fence or commentary. A new-scene draft has one heading; a body-only revision repeats the header and omits the fixed heading. These are workstation task conventions, not additional file-format syntax. For the full authoring workflow, see [AI screenplay authoring](ai-authoring.md#write-or-revise-with-scruple).

## Use Scruple with Scrupulous

The desktop and web app can open and export `.scrupule` files. The CLI can convert between Scruple and the complete native document:

```sh
scrupulous-studio-cli convert draft.scrupulous draft.scrupule
scrupulous-studio-cli convert draft.scrupule imported.scrupulous
```

To write a native screenplay directly from a model-generated Scruple file:

```sh
scrupulous-studio-cli screenplay write draft.scrupulous draft.scrupule --format scruple
scrupulous-studio-cli validate draft.scrupulous
```

Use Scruple for compact screenplay input and output from the AI commands:

```sh
scrupulous-studio-cli screenplay inspect draft.scrupulous --format scruple
scrupulous-studio-cli screenplay scene draft.scrupulous 8 --format scruple
scrupulous-studio-cli screenplay append draft.scrupulous revised.scrupulous next-scene.scrupule --format scruple
```

The CLI can also read or write standard input and output where the command supports `-`. See [AI screenplay authoring](ai-authoring.md) for stdin workflows, scene-sized editing, context retrieval, and planning commands.

## Preservation and limits

Scruple v1 carries screenplay paragraph text, element types, the six title-page text fields, scene numbers, scene synopses, omitted state, dual-dialogue cues, and whole-paragraph styles. It does not carry the full native document.

The following data is outside the v1 schema and is not preserved by a Scruple round trip:

- Stable paragraph IDs, document identity, and native document settings.
- Inline style ranges, revisions, deletion marks, alternate dialogue takes, and paragraph-format overrides.
- Attached notes, production tags, schedules, beats, scene-mapping answers, and story planning.
- Title-page layout, title-page formatting, and images.

The reader enforces a 16 MiB file limit and a 50,000-paragraph limit. Scruple exports are also limited to 16 MiB. Use a native `.scrupulous` file or workspace when the omitted data matters.

## Versioning

This implementation reads and writes only Scruple version 1 JSON Lines. It rejects unsupported versions and unknown header, title-page, and paragraph-record keys instead of guessing how to interpret them. Style objects support only the five documented booleans. A future incompatible schema must use a new version and document its migration or compatibility behavior.
