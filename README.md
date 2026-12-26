<h1 align="center">Scrupulous</h1>

<p align="center">
  <b>Screenwriting, production revisions and story planning; an open-source, clean-room reimplementation of popular screenwriting workflows, rebuilt in pure Rust.</b>
</p>

<p align="center">
  An independent, open-source screenwriting project for macOS, Windows and Linux.
</p>

<p align="center">
  <a href="#license-and-credits"><img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-8b5cf6"></a>
  <img alt="Written in pure Rust" src="https://img.shields.io/badge/pure-Rust-6a3fd6?logo=rust&logoColor=white">
  <img alt="Runs on macOS, Windows and Linux" src="https://img.shields.io/badge/runs%20on-macOS%20%7C%20Windows%20%7C%20Linux-8b5cf6">
  <a href="#status"><img alt="Status: release 0.7.1" src="https://img.shields.io/badge/status-release%200.7.1-6a3fd6"></a>
</p>

<br>

<p align="center">
  <img src="docs/user-manual-assets/scrupulous-hero.png" alt="Scrupulous in Page View with Dark with Light Page theme, editing Turning Over a New Leaf by Anthony Huben: two outline lanes, page ruler, scene navigator, and Scrupulous Screenplay typography" width="100%">
</p>

<p align="center"><sub><i>Turning Over a New Leaf</i>, by Anthony Huben: a complete multi-scene screenplay in Scrupulous's Page View, with two outline lanes, a page ruler, the scene navigator, and Scrupulous Screenplay typesetting.</sub></p>

<p align="center">
  <a href="#write-and-format">Write</a> ·
  <a href="#views-and-workspace">Views</a> ·
  <a href="#story-structure">Structure</a> ·
  <a href="#writers-workbench">Workbench</a> ·
  <a href="#production-and-revisions">Production</a> ·
  <a href="#title-page">Title Page</a> ·
  <a href="#formats-and-interchange">Formats</a> ·
  <a href="#typography">Typography</a> ·
  <a href="#performance">Performance</a> ·
  <a href="#built-for-agents">Agents</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="#documentation">Docs</a> ·
  <a href="#status">Status</a>
</p>

<br>

Scrupulous is a native screenwriting, novel-writing, and production application with keyboard shortcuts, automatic screenplay element transitions, outline lanes, index cards, and beat boards. Written in 100% pure, safe Rust with zero Electron, Node, Python, C++ or WebKit dependencies, it offers Scrupulous Screenplay and Scrupulous Screenplay Sans as screenwriting display fonts. Scrupulous Screenplay is the default editor font and the font for screenplay PDF exports. Novel manuscripts offer Scrupulous Novel, Scrupulous Novel Sans, and Scrupulous Academic for display. Frame-accurate pagination runs on integer text positions and point geometry, so page counts never drift. And every action in the app is a typed command that an AI agent or script batch can drive as precisely as a human writer.

<br>

## Write and format

<p align="center">
  <img src="docs/user-manual-assets/page-view.png" alt="Page View with centered paper, a margin ruler, outline lanes, and the inspector" width="100%">
</p>

<p align="center"><sub>Page View with centered paper, the indent ruler, two outline lanes, and the inspector.</sub></p>

**A screenwriting flow your hands already know.** Document title and toolbar, two outline lanes, page ruler, scene strip, centered paper, and a compact status bar. Light, Dark, and Dark with Light Page themes cover every surface.

- **The Elements state machine.** Switch paragraph kinds with instant keyboard flow: `Tab` cycles element types, `Enter` advances to the natural next element (Scene Heading → Action, Character → Dialogue, Parenthetical → Dialogue), `Shift+Enter` inserts an explicit line break, and `Backspace` at the start merges elements cleanly. Hold `Cmd`/`Ctrl` for the visual element palette. New screenplays initialize with an empty Scene Heading ready to write.
- **Multi-Cam Sitcom template.** Choose **New Multi-Cam Sitcom** from File or the welcome screen, or choose **Multi-Cam Sitcom** when creating a project document. The classic television layout defaults to 12-point Scrupulous Screenplay, uppercase action, underlined scene headings, narrower cue/speech indents, double-spaced dialogue and new-page act headings. Choose a different display font for Screenplay and Multi-Cam Sitcom modes in Writer’s Preferences; screenplay exports use Scrupulous Screenplay. Existing scripts can use **Elements Settings → Apply a Template → Multi-Cam Sitcom**; applying it is undoable.
- **Storyboard mode.** Choose **New Storyboard**, directly below **New Multi-Cam Sitcom** in File or the welcome screen. Scene Headings group 16:9 Shot Panels with separate **Action Description** and **Dialogue** boxes. Graphite-inspired drawing includes editable Bézier pen paths, smoothed pencil strokes, point/handle editing, multi-selection, resize/rotate handles, snapping, fill/stroke/opacity controls, layer ordering and visibility/locking, zoom/pan, and SVG drawing import/export. Drawing gestures and property edits support undo/redo. Native `.scrupulous-board` files, projects and recovery retain artwork; older Storyboards remain compatible. See [the Storyboard drawing guide](docs/storyboard.md).
- **Pitch Deck mode.** Choose **File → New Pitch Deck**, then click a slide title, body, or photo area to edit it. Select text to use the formatting icons. Use **New Slide Layouts** to start with a preset or a blank canvas, and **Insert Object** to add text boxes, rectangles, and ellipses. Drag objects to move them, use the corner handle to resize them, and double-click to edit their text. **Slide Design** controls object colors, text size, alignment, layer order, and slide backgrounds. Use **Slide Sorter** to reorder slides and **Notes** for talking points. While presenting, press **P** to switch to the in-window Presenter View with notes, a next-slide preview, and an elapsed timer. Save to `.scrupulous-deck` to keep the deck editable.
- **Screenplay-aware proofing.** Action and dialogue receive repeated-word, article, punctuation, sentence capitalization, contextual word-choice, apostrophe, and introductory-comma checks. Action narration also gets modal and long-sentence checks. Screenplay action and dialogue are not restricted to a narrative tense. General and compound-subject agreement checks are disabled for screenplays. The language rules include screenplay-friendly checks such as plural nouns after “one of the,” while parentheticals use a narrower set. Scene headings check `INT.`/`EXT.` prefixes, and scene headings, character cues, transitions, and shots get uppercase formatting checks. [Browse the individual grammar rule modules](crates/suggest/docs/grammar-rules.md).
- **Writing View vs. Page View.** Toggle between **Writing View** (Normal view: continuous paper with subtle break lines) and **Page View** (distinct physical sheets with realistic page gaps and thin edges). Both retain direct in-place typing, rich text selection, inline formatting (`⌘B`, `⌘I`, `⌘U`), spellcheck proofing, and unlimited undo.
- **Storage Bins.** Open the **Storage Bins** tab in the Inspector to keep screenplay snippets, notes, and checklists beside the document. Drag selected text onto the shelf to move it; hold **Option** (Alt) to shelve a copy. Snippets retain screenplay formatting and record their source scene. Use **Insert copy** to insert a snippet after the current cursor or selection while keeping it on the shelf, or drag a snippet back into the script to move it out. Add and edit notes, manage checklist items, reorder cards, filter by type, and search their contents. Cards are saved with the document in native Scrupulous files and projects.
- **Fixed margin ruler & zoom.** A precision inch ruler tracks the selected element's left and right margins; toggle it with **View ▸ Ruler** (`⌘R`). Status zoom presets range from 60% through 500% alongside responsive **Fit Width** that automatically recalculates when panels open or close.
- **Quick Query.** Start a line with `/` and press Return for an attributed offline answer. Try `/define drift` for a short definition, `/compare drift` to compare WordNet, Wiktionary and both Webster editions, or `/all quiet` for an overview across sources. Explore numbered meanings with `/senses bank`, then use `/sense 2 bank` for examples and word choices specific to that meaning. Filter by part of speech with `/verb drift`.
  - **Word choice.** `/consensus quiet` shows synonyms and antonyms listed by at least two sources, with credit for each word. `/thesaurus quiet` gives the complete deduplicated lists, including terms that change roles across senses. `/related quiet` separates WordNet categories, Roget concepts and short Webster glosses. Try `/examples drift` and `/forms swim` for usage.
  - **Sound and rhythm.** `/sound night` combines Wiktionary and CMUdict pronunciation data, rhymes, near rhymes, homophones and alliteration. Try `/rhyme 2 design` for two-syllable matches or `/syllables a quiet night` for a phrase count.
  - **Cross-reference.** Use `/sources quiet` or `/explore quiet` to inspect coverage, `/evidence quiet` for per-word source attribution, `/relate quiet | silent` to compare words, and `/concepts quiet` or `/concept 1` to browse Roget concepts.
  - **Discovery.** `/browse moon` searches prefixes across the bundled lists. Try `/spell beleive`, `/names Akal` or `/name Akala`. Use `/sources` to choose a particular reference, `/help` for commands and `/clear` to remove answers. [Quick Query command guide](docs/user-manual.html#quick-query)
- **Optional local facts.** In the desktop editor, enter `/fact settings` or open **Writer’s Preferences → Workspace → Quick Query**. Enable the local fact model and choose **Download model**. Once installed, questions such as `/Who invented the telephone?` can fall back to the on-device model when the bundled dictionaries have no answer. `/fact` followed by a question asks the model directly. Model answers are labeled as unverified.
- **Show Invisibles (`⌘J` / `Ctrl+J`).** Reveal space dots, tab arrows, line-break arrows, and paragraph marks (`¶`) in Writing View, Page View, and split previews. Marks adapt to the active manuscript font and never alter pagination, clipboard data, saved scripts, prints, or exports.
- **Smart copy and paste.** Screenwriting mode preserves bold, italic, underline, and strikethrough, cleans excess spaces, and fits pasted text into the surrounding sentence. Source detection retains screenplay elements, restores document paragraphs, and unwraps page-wrapped prose. HTML lists retain their labels, headings retain emphasis, and tables become readable rows. Each paste is one undoable edit.
- **Fountain clipboard integration.** Use **Edit ▸ Copy as Fountain Text** to serialize selections with Markdown emphasis and standard Fountain structural markers. **Copy as Plain Text** strips formatting for clean, readable dialogue. **Paste Fountain Text** parses clipboard Fountain into native elements, replacing the selection or whole screenplay in a single undoable step.
- **41 curated document themes.** Switch paper-and-ink styling in real time via **View ▸ Theme & Appearance ▸ Document Themes…**. 21 light papers (Bright White, Newsprint, Ivory, Latte, Sepia, Solar, Peach, Ice, Aqua, Periwinkle, Mint, Sage, Rose, Orchid and more) serve Light and Dark with Light Page; 20 dark papers (Slate, Graphite, Espresso, Ember, Midnight, Abyss, Dusk, Forest, Moss, Terminal, Plum, Wine, Synth, High Contrast and more) serve Dark. Themes are grouped into Neutral, Warm, Cool, Nature, and Bloom families with jump chips, and each preview shows paper, ink, and selection color. A **Custom** theme lets you pick your own paper, ink, and selection colors with live preview and a contrast readout, start from any built-in theme, auto-fix ink and selection for legibility, and remembers your colors between sessions. Presets are contrast-filtered (≥ 4.5:1) for Light, Dark, and Dark with Light Page app appearances. Prints and PDF exports preserve standard industry white paper and black ink.

<p align="center">
  <img src="docs/user-manual-assets/themes.png" alt="Themes window with Pressroom selected, previewing a screenplay page beside the Inspector’s scene list"><br>
  <sub><b>41 Document Themes + Custom.</b> Preview the toolbar, screenplay, and Inspector together as you choose a palette.</sub>
</p>

<br>

## Views and workspace

<p align="center">
  <img src="docs/user-manual-assets/scrupulous-split.png" alt="Vertical split editor with live Page Preview on the right" width="100%">
</p>

<p align="center"><sub>Vertical split view: active editing on the left alongside a live, fully paginated print preview on the right.</sub></p>

- **Split editing.** Open vertical or horizontal split views with an interactive editor in one pane and a real-time, read-only page-preview pane in the other. Both panes stay synchronized as you type.
- **Dedicated workspaces.** Switch seamlessly between **Writing View**, **Page View**, **Index Cards**, **Beat Board**, **Scene Mapping**, **Writing Stats**, and **Projects**.
- **Status bar.** Live page and scene indicators, active element shortcuts, word-count sprint timer, Typewriter Mode toggle, theme switcher, and zoom slider.
- **Clean document lifecycle.** Launches into an uncluttered welcome screen when no document is active. Close Screenplay (`⌘W`) returns to the welcome state without terminating the process, while Quit (`⌘Q`) cleanly shuts down after prompting to save pending work.

### Transcription Library

Open **Transcription Library** from the welcome screen or the **View** menu, then choose a folder. The library reads subtitle tracks and supported screenplay and document formats, including Final Draft (.fdx), Fountain, Fade In, Highland, WriterDuet, Trelby, Celtx, StudioBinder, Scrupulous screenplays, storyboards and pitch decks, Word, OpenDocument, Rich Text, AbiWord, EPUB, HTML, Markdown, Org-mode, LaTeX, Typst, AsciiDoc, reStructuredText, and plain text files. It also reads text already present in PDFs, without running OCR; image-only PDFs cannot be read, and other image-based formats are excluded. Source files stay read-only. The resizable Inspector lists files from the chosen folder and its subfolders. Filter by filename, subfolder, or format, and sort by path, duration, or text count. On desktop, use **Reload Library Folder** to pick up file changes.

Search the whole library, the filtered list, or the current file. Use case matching, whole words, regular expressions, and optional time bounds for timed tracks. Phrases can span consecutive cues or document paragraphs, or you can keep each match within one cue or paragraph. Results are grouped by file. Click a result or use **Previous** and **Next** to jump to it. Right-click a result to copy the match or its citation. **Export Search Results** saves a CSV with file paths, timestamps or paragraph numbers, matched text, and context.

In the reader, enter a timestamp to jump within a timed track. Select any cue or document paragraph to bookmark it or copy a citation with its path, position, and text. Use **A−** or **A+** to change text size. Bookmarks are saved locally and appear in the Inspector when you reopen the folder.

### AI-Assisted Workstation

In desktop Writing View or Page View, choose **View > AI-Assisted Workstation** to open the left panel. Select a local creative-writing model and attach Markdown files for genre and tone, scene, or character context. In Compose, choose **Fast** for direct writing, **Balanced** for planning, or **Deep** for analysis, planning, critique and a rewrite. Compatible models can use a bounded native thinking pass. Draft a new scene with an optional eight-beat limit, revise a scene body, or rewrite just the Action or Dialogue paragraph at the cursor. Review the screenplay preview, switch to **Edit Scruple** for corrections, then apply the scene as one undoable edit. [Workstation and model details](crates/automate/README.md#ai-assisted-workstation)

### Video Review

Video Review is powered by [Automate](crates/automate/README.md) on desktop.

Open **Video + Subtitles Mode** on desktop and import a non-fragmented MP4 or an MKV with H.264 video (progressive 8-bit 4:2:0) and its matching timed-text file, or open a saved media project. MKV support uses Scrupulous's built-in Matroska indexer; other video codecs are not yet supported in this workflow. Select **Draft Action** next to a representative still or **Draft Missing Actions** to fill blank Action fields across the review. Each draft uses the first cue’s still for its shot and goes before that cue’s dialogue. Edit drafts in place, save them with the media project, or use **Create Screenplay** to bring them into a script.

**Clear All Action Blocks** asks you to confirm permanent deletion of all drafted and handwritten Action text in the current review. After confirming, use **Save Project** to write the change to disk.

The drafting prompt asks for 2 to 4 short sentences or fragments describing visible details across the foreground, midground, and background. Scrupulous assembles them into one Action block capped at 240 characters, including spaces and punctuation. It emphasizes concrete nouns, active present tense, visible emotion, and concise physical details. If inference stalls on a frame, Scrupulous restarts the vision worker and continues. Completed drafts stay in the review when you cancel.

Choose a Gliese Abliterated Caption model in the **Drafting model** menu: 0.8B (837 MB, Q6_K), 2B (1.64 GB, Q4_K_M), or 4B (1.86 GB, IQ2_XS). You can also choose Gemma 3 4B Abliterated (2.79 GB, Q3_K_S). Sizes include each model’s vision projector. The Gliese 4B model uses a very low-bit quantization to stay under 2 GB, which can reduce caption quality. Scrupulous downloads the selected model the first time you draft with it; **Open Model Folder** opens that model’s cache. Drafting works offline after download, and screenshots stay on your device. [0.8B model](https://huggingface.co/prithivMLmods/Gliese-Qwen3.5-0.8B-Abliterated-Caption) · [2B model](https://huggingface.co/prithivMLmods/Gliese-Qwen3.5-2B-Abliterated-Caption) · [4B model](https://huggingface.co/prithivMLmods/Gliese-Qwen3.5-4B-Abliterated-Caption) · [Gemma 3 4B Abliterated model](https://huggingface.co/jwest33/gemma-3-4b-it-null-space-abliterated-GGUF)

<br>

## Story structure

<p align="center">
  <img src="docs/user-manual-assets/index-cards.png" alt="Index Cards view with scene excerpts, card colors, and the selected scene synopsis in the inspector" width="100%">
</p>

<p align="center"><sub>Index Cards with scene excerpts and inspector controls for the selected scene.</sub></p>

**Outline, organize, and structure your narrative visually.**

- **Outline Editor.** Two persistent outline lanes above the script canvas: an upper lane for Sections (Acts) and a lower lane for linked Beats, complemented by a clickable timeline ruler and scene strip.
- **Index Cards.** Rectangular, full-color cards with blue scene headings, page numbers, and red scene dividers. Toggle between **Index Cards** (script text excerpts) and **Index Cards – Summary** (editable scene summaries). Set column density from 1 through 9 cards across (**View ▸ Cards Across**). Reorder entire scenes by dragging cards; right-click for color palettes and scene insertion.
- **Beat Board.** An expansive line-grid canvas for freeform beat plotting. Double-click empty space to create a beat card, double-click titles to edit, type rich body notes, and drag cards freely. Enable **Grid Snapping** for alignment, displaying a clickable page badge on each linked beat.
- **Scene Mapping.** A dedicated analytical board with one card per scene (including unfinished and omitted scenes). Track the core dramatic engine of every scene:
  - **Intention:** what the character wants, needs, or strives for.
  - **Obstacle:** what or who stands in the way of achieving that goal.
  - **Reaction:** what the character does as a result, or instead.
  Drag scene headings to rearrange cards, zoom freely, enable grid snapping, or use **Arrange in Script Order** to restore sequence while preserving notes. A live completion counter tracks fully developed scenes.

<table>
  <tr>
    <td width="50%" valign="top" align="center">
      <img src="docs/user-manual-assets/beat-board.png" alt="Beat Board with colorful cards arranged on a line grid"><br>
      <sub><b>Beat Board.</b> Color-coded beats, grid snapping, zoom, and live scene links.</sub>
    </td>
    <td width="50%" valign="top" align="center">
      <img src="docs/user-manual-assets/scene-mapping.png" alt="Scene Mapping board tracking Intention, Obstacle, and Reaction per scene"><br>
      <sub><b>Scene Mapping.</b> Track Intention, Obstacle, and Reaction for every scene.</sub>
    </td>
  </tr>
</table>

<br>

## Writer's workbench

Professional screenwriting demands focused writing environments and deep analytical insights into your story's cast and structure.

<p align="center">
  <img src="docs/user-manual-assets/names-database.png" alt="Names Database dialog searching 204,574 names across 182 categories"><br>
  <sub><b>Names Database.</b> 204,574 names in 182 categories from BeatPlugins/Trelby with prefix search.</sub>
</p>

- **Typewriter Mode (`⌘⇧T` / `Ctrl+Shift+T`).** Toggle focused writing from the status bar or View menu in Writing and Page views. Typewriter Mode centers the active line, dims surrounding paragraphs, and hides writing panels. Freshly typed characters strike the page and settle as the ink fades into place. Adjust these effects in Typewriter Settings and press Escape to leave the mode.
- **Authentic typewriter audio.** Predecoded mechanical audio samples (`keyany.wav`, `keyenter.wav` from FocusWriter) driven by a dedicated, nonblocking background audio worker. Key clicks fire for typed text, returns, deletions, and element tabs; rapid typing never buffers delayed clicks or freezes the UI.
- **Native MP3 soundscapes.** Scrupulous’s local Rust Layer III codec decodes one MP3 audio frame at a time, retaining the compressed tracks while buffering only the current decoded frame. Ambient playback no longer depends on a third-party MP3 decoder.
- **Table Read.** Open **Tools ▸ Table Read…** to hear the screenplay with local system voices. Assign voices to individual characters, choose a narrator voice, set the reading speed, and include or skip scene headings, action, parentheticals, transitions, and character cues. The editor scrolls with playback and estimates a word highlight from the chosen speech rate. macOS uses `say`; Windows uses System.Speech; Linux requires `espeak-ng` or `espeak`. Voice playback stays on the device and does not require a network connection.
- **Names Database.** Open **Tools ▸ Names Database…** to browse **204,574 names in 182 categories** (sourced from BeatPlugins and Trelby). Instant prefix search, filter by category or gender (Any/Women/Men), copy names to the clipboard, or insert them directly into the script as uppercase Character cues or prose text with revision tracking and undo.
- **Character report.** The Writing Stats workspace lists speeches, laid-out dialogue lines, words per speech, dialogue share, and scene count for each character. Expand a character to see the script pages and normalized locations where they speak.
- **Rename Character.** Open **Tools ▸ Rename Character…** to safely rename characters across an entire script. Distinguishes exact dialogue cues from narrative prose mentions, retains character extensions like `(V.O.)` and `(CONT'D)`, preserves dual-dialogue configurations and imported FDX formatting runs, updates SmartType dictionaries, and provides a staged preview before committing as a single atomic undo step.
- **Map Appearances by Scene.** Open **Tools ▸ Map Appearances by Scene…** for a colored timeline tracking **Characters**, **Locations**, **Hashtags**, or **Custom Entity Types** (e.g. regex patterns like `@(\w+)` for props or costumes). Scene coverage is measured in exact page eighths using Scrupulous's layout engine. Click any scene bar to jump directly to that point in the script, or export complete CSV/JSON reports.
- **Gender Analysis.** Open **Tools ▸ Gender Analysis…** for character breakdowns by dialogue share, lines spoken, and word counts. Features automatic role-word detection (`GIRL`, `BOY`, `MOM`, `DAD`, `WOMAN`, `MAN`), manual override support, Bechdel-Wallace scene counters (scenes where two or more women speak), and direct export to paginated analytical PDF reports.

<table>
  <tr>
    <td width="50%" valign="top" align="center">
      <img src="docs/user-manual-assets/rename-character.png" alt="Rename Character tool reviewing dialogue cues and prose mentions"><br>
      <sub><b>Rename Character.</b> Staged whole-script review, extension preservation, and atomic commit.</sub>
    </td>
    <td width="50%" valign="top" align="center">
      <img src="docs/user-manual-assets/appearance-map.png" alt="Map Appearances by Scene timeline chart showing characters across scenes in page eighths"><br>
      <sub><b>Map Appearances by Scene.</b> Entity timeline by scene, measured in exact page eighths.</sub>
    </td>
  </tr>
</table>

<br>

## Production and revisions

<p align="center">
  <img src="docs/user-manual-assets/revision-settings.png" alt="Revision settings with colored revision sets, display filters, mark placement, and PDF output options" width="100%">
</p>

<p align="center"><sub>Revision settings for colored drafts, visible revisions, margin marks, and revised-page PDF output.</sub></p>

- **Industry-standard revision cycles.** Standard colored drafts: White, Blue, Pink, Yellow, Green, Goldenrod, Buff, Salmon, and Cherry. Configure custom sets, dates, revision marks (`*`), and Full Draft baselines. Filter views by Active Set, All Revisions, Collated Script, Revisions Since Latest Full Draft, or Clean View.
- **Word-level revision tracking.** Text changes retain revision associations across edits; deletions preserve margin marks. Use **Mark Revised** (`⌘]`) and **Clear Revised** (`⌘[`) on selections or elements, and jump between changes with **Go to Next Revision** (`⌘⇧R`).
- **Scene numbering.** Suffix (`1A`) and Prefix (`A2`) numbering schemes, left and right margin placement, start offsets, lock/unlock switches, and scene omission tools. Scene numbers use the selected screenwriting display font in the editor, and Scrupulous Screenplay in PDF exports, independent of heading styling. Omitted scenes output numbered `OMITTED` placeholders while preserving original scene content in the data model.
- **Page locking & A-pages.** Lock page boundaries (`Production ▸ Lock Pages`). Insertions generate lettered overflow pages (e.g. `23A`, `23B`) without shifting subsequent locked page starts. Adjust boundaries, relock from specific paragraphs, edit printed page labels, or unlock pages individually.
- **Production properties & breakdowns.** Tag script paragraphs (Props, Wardrobe, Cast, Vehicles) and configure scene properties (story day, time of day, running seconds, studio, budget, act). Export production schedules and breakdown sheets to CSV.

<table>
  <tr>
    <td width="50%" valign="top" align="center">
      <img src="docs/user-manual-assets/schedule.png" alt="Production schedule grid with scene strips and meal breaks"><br>
      <sub><b>Shooting Schedules.</b> Scene strips, day breaks, running minutes, and CSV exports.</sub>
    </td>
    <td width="50%" valign="top" align="center">
      <img src="docs/user-manual-assets/writing-stats.png" alt="Writing statistics and production reports"><br>
      <sub><b>Production Reports.</b> Tag breakdowns, character statistics, and schedule summaries.</sub>
    </td>
  </tr>
</table>

<br>

## Title page

<p align="center">
  <img src="docs/user-manual-assets/title-page.png" alt="Dedicated Title Page editor with on-paper fields and formatting toolbar" width="60%">
</p>

<p align="center"><sub>The Title Page editor: direct on-paper fields, typographic toolbar, image embedding, and print to PDF.</sub></p>

- **Dedicated paper editor.** Edit Title, Credit, Author, Source, Draft Date, and Contact Information directly on the page layout.
- **Formatting toolbar.** Bold, italic, underline, uppercase, strikethrough, and Left / Center / Right / Justified alignment for every title field.
- **Artwork embedding.** Insert an image (PNG up to 1 MiB and 4096px per side) centered above the title block.
- **Print to PDF.** Generate a clean, standalone, single-page title PDF or include the title page with your complete screenplay export.

<br>

## Formats and interchange

Import and export scripts in formats including Final Draft FDX and Fountain.

| Format | Open | Save / Export | Preserves | Notes |
|---|:---:|:---:|---|---|
| **`.scrupulous`** | ✓ | ✓ | Native screenplay-like document | Compact gzip JSON; title styles, embedded PNG, revisions, page locks, scene mapping, schedules, and named milestones |
| **`.scrupulous-deck`** | ✓ | ✓ | Complete native pitch deck | Compact gzip JSON; slides, objects, layouts, notes, images, and presentation state |
| **`.scrupulous-board`** | ✓ | ✓ | Complete native storyboard | Compact gzip JSON; panels, drawings, vector paths, transforms, styles, and layer state |
| **`.scrupulous-subs`** | ✓ | ✓ | Complete native subtitle track | Compact gzip JSON; timed cues, text, and document settings |
| **Subtitle text (`.srt`, `.vtt`, `.ass`, `.ssa`)** | ✓ | ✓ | Timed cue text and start/end times | Export as SubRip, WebVTT, Advanced SubStation Alpha, or SubStation Alpha; ASS/SSA use a default style |
| **`.scrupulous-project`** | ✓ | ✓ | Complete multi-document workspace | Compact gzip JSON; projects, categories, archives, scripts, notes, and attached native file paths |
| **Final Draft `.fdx`** | ✓ | ✓ | Direct read, edit, and save | Retains native XML, mixed-style text runs, dual dialogue, ScriptNotes, anchored production tags, revision tables, locked pages, and omitted scenes |
| **Fade In `.fadein`** | ✓ | ✓ | Native ZIP with Open Screenplay Format XML | Custom elements, paragraph formatting, dual dialogue, title fields, notes, synopses, scene numbers, paragraph-boundary page locks, and revision marks |
| **AbiWord `.abw`** | ✓ | ✓ | Import and export | AWML XML; screenplay elements, title-page fields, paragraph styles, inline emphasis, page size, and page breaks. Images, tables, headers/footers, footnotes, and comments are not retained |
| **WriterDuet `.wdz`** | ✓ | ✓ | Import and export | Reverse-engineered WriterDuet/WriterSolo archive; maps core screenplay elements, title page, page breaks, and whole-line bold/italic/underline. Collaboration history, comments, revisions, dual-dialogue pairing, scene numbers, omitted-scene state, and images are not retained |
| **Fountain (`.fountain`, `.txt`)** | ✓ | ✓ | Open and Export | Screenplay elements, custom title metadata, scene numbers, dual dialogue, outlines, inline and standalone notes, boneyards, and mixed emphasis |
| **Markdown (`.md`, `.markdown`)** | ✓ | Export as `.markdown` | Standard Markdown import and export | Headings, emphasis, dialogue blockquotes, YAML front matter, footnotes, pipe tables, task lists, and screenplay title metadata |
| **AsciiDoc (`.adoc`, `.asciidoc`)** | ✓ | ✓ | Import and export | Screenplay and novel paragraph roles, headings, title metadata, page breaks, and paragraph-level emphasis |
| **LaTeX (`.tex`)** | ✓ | ✓ | Import and export | Scrupulous screenplay macros, common sectioning commands, title-page text, basic environments, and paragraph-level emphasis |
| **Org-mode (`.org`)** | ✓ | ✓ | Import and export | Headings, TODO states, tags, title keywords, properties, lists, screenplay roles, and paragraph-level emphasis |
| **reStructuredText (`.rst`)** | ✓ | ✓ | Import and export | Headings, fields, lists, literal blocks, admonitions, and paragraph-level emphasis; Sphinx directives are not executed, and tables flatten to text |
| **PDF (`.pdf`)** | ✓ | ✓ | Screenplay text import and professional publication export | Imports a matching attached source in a supported screenplay format when present; otherwise imports selectable text and locally OCRs JPEG, raw, Flate, LZW, RunLength, and supported CCITT scans, with scanner-dust cleanup, deskew, orientation recovery, dense-page detail passes, dual-dialogue reconstruction, and optional installed Tesseract for faint typewriter text. PDF title, author, and clear adaptation-subject metadata can fill missing cover fields, and page statistics help validate attached sources; exports exact Letter, A4, Legal, A5, or B5 pagination, embedded Scrupulous Screenplay for screenplays and Scrupulous Novel for novels, revision marks, colored paper backgrounds, optional notes, or revised-pages-only output. The image-based option uses the same page, title-page, revision-color, filtering, notes, and watermark controls and embeds each rendered page as a non-selectable raster image |
| **PNG (`.png`)** | ✓ | ✓ | Single-page scan import and page-image export | Imports a PNG through the same scan OCR, preview, and review pipeline as PDF; exports the title page and document pages as separate PNG files into a chosen folder |
| **CBZ (`.cbz`)** | ✓ | ✓ | Multi-page comic archive import and page-image export | Imports JPG, PNG, and WebP pages in natural filename order through the PDF OCR, preview, and review pipeline; exports rendered pages as a CBZ containing lossy WebP images at quality 90 |
| **Page image ZIP (`.zip`)** | | ✓ | Per-page image archive export | Exports one WebP, PNG, JPG, or SVG image per page, named from the source filename or title-page title, with `Untitled` as the fallback; supports up to 999 pages |
| **Production CSV** | | ✓ | Breakdown and schedule export | Quoted CSV sheets for production schedules, scene properties, tag breakdowns, and appearance timelines |

- **Live scan import previews.** Loading PDF, PNG, or CBZ shows the page scan beside incoming extracted text, with the latest recognized row highlighted, page progress, recognition stages, elapsed time, zoom/fit, auto-follow and cancellation. Compact windows use Page Preview / Extracted Text tabs. Selectable PDFs show their extracted text layout. See the [PDF import guide](docs/pdf-import.md).
- **Native FDX round-tripping.** Scrupulous retains the source XML and updates it as you edit. Native ScriptNotes, anchored production tags, revisions, locked pages, and omitted scenes travel with the screenplay. See [FDX compatibility and limits](docs/formats.md#native-fdx-workflow).
- **Pure Rust XML engine.** Implemented with `quick-xml`. Does not resolve DTDs or external entities, and enforces bounded XML structure while rejecting malformed documents.
- **Atomic persistence, recovery, and Backup Vault.** Document writes use temporary files, flush buffers, and atomic renames. Workspace recovery snapshots are saved every 15 seconds while edits are pending. The per-screenplay **File ▸ Backup Vault…** keeps up to 30 exact pre-save copies and 30 five-minute autosaves per saved screenplay; preview and restore a point while preserving the current saved file in the vault.

<br>

## Typography

Hollywood screenplay standards use 12-point, 10-pitch monospace type. Scrupulous Screenplay is the default screenwriting display font and the font for screenplay PDF exports. Choose Scrupulous Screenplay Sans under **Writer’s Preferences → Screenplay**. Screenplay SVG page exports use Scrupulous Screenplay Sans.

In a novel, choose **Scrupulous Novel**, **Scrupulous Novel Sans**, or **Scrupulous Academic** under **Writer’s Preferences → Novel → Novel Display Font**. The choice applies to the writing editor and Page View. Novel PDF exports use Scrupulous Novel.

Studio bundles upright and italic variable faces in OpenType collections for all four families through `scrupulous-studio-fonts`. In the **Screenplay** and **Novel** sections of Writer’s Preferences, adjust **Regular weight** from 400 to 550 and **Bold weight** from 600 to 700 in steps of 25. Each setting also applies to its italic face. The display defaults and export weights are 400 and 700.

<br>

## Performance

Built for feature-film scripts. Long documents process only visible pages while maintaining focused editors and selections outside the viewport.

Benchmarked on macOS on **2026-10-31**, including **1,000-page production scripts** with revision ranges and locked pages. Values are median run means across three runs ([measurement details](docs/performance.md)).

| CPU work | Mean time |
|---|---:|
| Format a complete 105-page script | 11.89 ms |
| 1,000-page warm frame | 1.48 ms |
| 1,000-page scrolling | 0.83 ms |
| 1,000-page typing | 15.54 ms |
| 1,000-page production scrolling | 0.90 ms |

The five-track ambient audio benchmark streams compressed tracks and measures **15.62 MiB peak resident memory** for the benchmark process.

- **Bounded editor state.** Visible sheets mount editors and proofing; inactive paragraph states and duplicate local undo histories are released. Document switches clear cached editor state and textures.
- **Atomic bulk edits.** Multi-paragraph formatting performs one pagination pass and one undo step. History moves documents instead of copying them and caches its memory estimates.
- **Reusable pagination analysis.** Unchanged paragraphs reuse wrapping and sentence measurements. Sentence boundaries and locked-page references use indexed searches.
- **Virtualized navigation and cached assistance.** Offscreen navigator rows and timeline labels skip widget construction and text layout. Completion, proofing, scene/page indices, and document metrics reuse cached results.

<br>

## Built for agents

Every user action, menu item, button, drag, and shortcut maps to a strongly typed, serializable `scrupulous_studio_engine::Command`.

AI agents and automated batch pipelines can inspect, edit, number, structure, and export screenplays headlessly through `scrupulous-studio-cli` using JSON-Lines (`.jsonl`) streams:

```jsonc
// commands.jsonl
{"command":"set_text","id":4,"text":"EXT. DESERT HIGHWAY - DAWN"}
{"command":"set_kind","id":4,"kind":"SceneHeading"}
{"command":"insert","after":4,"kind":"Action","text":"Heat shimmers off the cracked blacktop."}
{"command":"insert","after":5,"kind":"Character","text":"BRANCH"}
{"command":"insert","after":6,"kind":"Dialogue","text":"We should have turned back at the river."}
{"command":"set_scene_mapping","scene":4,"mapping":{"intention":"Reach the border before sunrise","obstacle":"Engine radiator boils over","reaction":"Abandon the truck and proceed on foot"}}
{"command":"number_scenes","locked":true}
{"command":"add_revision","name":"Blue","color":[70,130,210],"date":"2026-10-17"}
{"command":"save_version","name":"Production Draft 1.0"}
```

Run batches atomically against any screenplay:

```sh
# Execute batch against input script, producing revised output
cargo run -p scrupulous-studio-cli -- run screenplay.scrupulous /tmp/revised.scrupulous commands.jsonl

# Pipe commands directly via stdin
cat commands.jsonl | cargo run -p scrupulous-studio-cli -- run screenplay.scrupulous /tmp/revised.scrupulous -

# Headless inspection and conversion
cargo run -p scrupulous-studio-cli -- inspect screenplay.scrupulous
cargo run -p scrupulous-studio-cli -- convert screenplay.scrupulous /tmp/screenplay.pdf
# Convert detected input from stdin to an explicitly selected stdout format
cat screenplay.fdx | cargo run -p scrupulous-studio-cli -- convert - - --to fountain
# Specify both formats while writing to a file
cat screenplay.fountain | cargo run -p scrupulous-studio-cli -- convert -i - -o /tmp/screenplay.fdx --from fountain --to fdx
# Diagnose a collection of screenplay PDFs into one machine-readable report
cargo run -p scrupulous-studio-cli -- diagnose-imports /path/to/pdfs/*.pdf > /tmp/pdf-import-diagnostics.json
cargo run -p scrupulous-studio-cli -- breakdown screenplay.scrupulous /tmp/breakdown.csv
cargo run -p scrupulous-studio-cli -- schedule screenplay.scrupulous /tmp/schedule.csv
```

The diagnostics report includes effective input-size limits, PDF page coverage for text operators and image XObjects, decoded-text volume and character quality, screenplay element counts, and aggregate extraction-status counts. PDF `conversion_limits` combine general layout boundaries with source-specific coverage gaps, unsupported content-stream filters, and suspicious decoded text. `screenplay_like` is true when an import has both scene headings and words; successful decoding alone does not imply the file was a screenplay or that all text decoded cleanly. See [the PDF importer feature map](docs/pdf-import.md) to locate the code for each diagnostic symptom.

Every command is validated against the document model before committing. If any command in a batch fails, the entire transaction rolls back, leaving your script untouched.

<br>

## Architecture

Scrupulous Studio’s Cargo workspace includes analysis, Switcher for conversion, Suggest for proofing, Soundscapes for audio playback, Playback for media formats, and Automate for desktop AI workflows. ScrupulousSandbox contains test fixtures and checks only.

```
crates/
├── analysis/   # scrupulous-studio-analysis: appearance maps, character reports, gender analysis and PDF reporting
├── automate/   # scrupulous-automate: Desktop Video Review and AI-Assisted Workstation
├── doc/        # scrupulous-studio-doc: Core screenplay data model, stable IDs, tags, schedules, validation
├── fonts/      # scrupulous-studio-fonts: Bundled screenwriting and novel fonts
├── layout/     # scrupulous-studio-layout: Screenplay geometry, grapheme wrapping, five paper sizes
├── playback/   # Media codecs and containers
├── soundscapes/ # scrupulous-soundscapes: Ambient audio, keystroke cues, and Musical Keys
├── suggest/    # scrupulous-suggest: Spelling, grammar, completion, and dictionary lookup
├── switcher/   # scrupulous-switcher: Import, export, format conversion, and PDF/OCR
├── engine/     # scrupulous-studio-engine: Validated command processor, undo/redo, atomic I/O
└── ui/         # scrupulous-studio-ui: egui desktop front-end, themes, boards, cards, snapshots
apps/
├── scrupulous-studio/       # Native desktop application shell (macOS muda menus, winit/eframe)
├── scrupulous-studio-cli/   # Headless CLI for inspection, conversion, CSV, and batch commands
└── scrupulous-studio-web/   # WebAssembly browser application
```

| Crate | Responsibility |
|---|---|
| [`scrupulous-studio-doc`](crates/doc) | Screenplays, free-form notes, library projects, stable integer IDs, scene metadata, tags, schedules, and schema migrations |
| [`scrupulous-studio-fonts`](crates/fonts) | Embedded Screenplay, Screenplay Sans, Novel, and Novel Sans faces with licenses |
| [`scrupulous-studio-layout`](crates/layout) | Point-based screenplay margins, grapheme-aware wrapping, Letter, A4, Legal, A5 and B5 pagination, dual dialogue, and locked page tracking |
| [`scrupulous-studio-analysis`](crates/analysis) | Appearance maps, character reports, gender analysis, and the Gender Analysis PDF |
| [`scrupulous-switcher`](crates/switcher) | Screenplay and document import, export, and conversion, including Fountain, native FDX with retained vendor XML, PDF/OCR, and the compact native document schema |
| [`scrupulous-studio-engine`](crates/engine) | Validated `Command` engine, undo/redo stack (128 snapshots / 32 MiB budget), atomic I/O, recovery, and production CSV |
| [`scrupulous-suggest`](crates/suggest) | Offline spelling, screenplay and novel grammar rules, word completion, and dictionary lookup |
| [`scrupulous-soundscapes`](crates/soundscapes) | Native ambient soundscapes, typewriter cues, and Musical Keys |
| [`scrupulous-automate`](crates/automate) | Desktop Video Review and AI-Assisted Workstation, local vision and text inference, and review project persistence |
| [Playback crates](crates/playback) | H.264, MP4, MKV, MP3, and WAV format support |
| [`scrupulous-studio-ui`](crates/ui) | Immediate-mode UI via `egui`, light/dark themes, 41 document styles, title editor, index cards, beat board, scene mapping, and snapshot renderer |
| [`scrupulous-studio`](apps/scrupulous-studio) | Native desktop shell: macOS AppKit system menu bar (`muda`), Windows, and Linux (OpenGL, Wayland/X11, ALSA audio) |
| [`scrupulous-studio-cli`](apps/scrupulous-studio-cli) | Headless inspection, format conversion, CSV exports, and command batch runner |
| [`scrupulous-studio-web`](apps/scrupulous-studio-web) | WebAssembly browser application |

- **Strict isolation.** Lower crates have zero GUI or windowing dependencies.
- **Safety guarantees.** Application crates deny unsafe code (`#![forbid(unsafe_code)]`), production unwraps, and panics.

<br>

## Everywhere

- **macOS:** Native AppKit menu bar using `muda`, standard `⌘`-shortcuts, dock integration, and dark mode awareness.
- **Windows:** Native DirectX/OpenGL windowing, standard Windows accelerators, portable builds, and atomic file saving.
- **Linux:** X11 and Wayland support via `eframe`/`glow`, XDG desktop portal file pickers, and ALSA typewriter audio.
- **Headless & CI:** Offscreen software rendering via `snapshot` example to render pixel-accurate egui snapshots without a display server.

<br>

## Library

The Library window lists public-domain screenplays and novels from the [GitHub library](https://github.com/anthonyhuben/ScrupulousStudio/tree/main/library). Choose **Download and open** for one document or **Download all** for the collection. Downloads are stored locally and can be opened offline after restarting Scrupulous.

Choose **Check for updates** to compare downloaded copies with GitHub, then **Download updates** to replace changed copies. Save edits to a separate document if you want to keep them. **Import folder…** copies recognized Library files from a selected folder into local storage, replacing matching cached copies. Desktop storage lives in the application data directory under `library`. The web app uses browser IndexedDB, which can be cleared by browser settings.

The catalog is included in the app, while Library downloads are excluded from application packages. See [attribution and rights information](ATTRIBUTION.md) for individual works.

## Get started

[Download Scrupulous for macOS, Windows, or Linux](https://github.com/anthonyhuben/ScrupulousStudio/releases/latest).

Requires Rust 1.95 or newer. Studio builds independently; its source workspace contains every production crate needed by the product. No Node.js, Electron, Python, or system font installations required for the build.

The desktop build also needs CMake, a C++ compiler, and libclang for the embedded llama.cpp runtime.

```sh
# Launch the desktop application (starts on the welcome screen)
cargo run -p scrupulous-studio

# Open with the bundled sample screenplay ("Turning Over a New Leaf")
cargo run -p scrupulous-studio -- --sample

# Launch in Dark theme
cargo run -p scrupulous-studio -- --sample --dark

# Open a native Scrupulous file or Final Draft FDX directly
cargo run -p scrupulous-studio -- screenplay.scrupulous
cargo run -p scrupulous-studio -- screenplay.fdx

# Build optimized release binaries
cargo build --release --workspace
```

### Release packages

- **macOS** — Apple Silicon, Intel, and universal DMGs with matching CLI ZIPs.
- **Windows** — x64, x86, and ARM64 installers and portable ZIPs.
- **Linux** — x86_64 and ARM64 AppImages, Flatpaks, Debian packages, RPMs, and FHS tarballs.
- **Web** — a static site ZIP with the Scrupulous editor and its PDF import worker.

See [Packaging and releasing](docs/releasing.md) for local build commands and the GitHub release workflow.

### CLI and inspection

```sh
# Inspect script elements, scenes, characters, and statistics
cargo run -p scrupulous-studio-cli -- inspect library/screenplays/turning-over-a-new-leaf.scrupulous

# Convert between formats (Scrupulous, FDX, WriterDuet, Fountain, PDF)
cargo run -p scrupulous-studio-cli -- convert library/screenplays/turning-over-a-new-leaf.scrupulous /tmp/screenplay.pdf

# Export production breakdown sheets and shooting schedules to CSV
cargo run -p scrupulous-studio-cli -- breakdown library/screenplays/turning-over-a-new-leaf.scrupulous /tmp/breakdown.csv
cargo run -p scrupulous-studio-cli -- schedule library/screenplays/turning-over-a-new-leaf.scrupulous /tmp/schedule.csv

# Create a native .scrupulous file from Fountain or structured JSON on stdin
cat draft.fountain | cargo run -p scrupulous-studio-cli -- screenplay write /tmp/draft.scrupulous

# Get the JSON draft contract or inspect ordered paragraphs and stable IDs
cargo run -p scrupulous-studio-cli -- screenplay schema
cargo run -p scrupulous-studio-cli -- screenplay inspect /tmp/draft.scrupulous

# Require and apply all eight story-level Story Embryo plot points before scene planning
cargo run -p scrupulous-studio-cli -- screenplay story-plan /tmp/draft.scrupulous > /tmp/story-plan-request.json
cargo run -p scrupulous-studio-cli -- screenplay story-plan-schema
cargo run -p scrupulous-studio-cli -- screenplay apply-story-plan /tmp/draft.scrupulous /tmp/draft.scrupulous story-plan.json

# Retrieve only the outline or one scene, then append a new draft chunk
cargo run -p scrupulous-studio-cli -- screenplay outline /tmp/draft.scrupulous
cargo run -p scrupulous-studio-cli -- screenplay scene /tmp/draft.scrupulous 1
cargo run -p scrupulous-studio-cli -- screenplay append /tmp/draft.scrupulous /tmp/draft.scrupulous next-scene.fountain

# Ask for a structured scene plan before drafting the scene
cargo run -p scrupulous-studio-cli -- screenplay plan /tmp/draft.scrupulous 1
cargo run -p scrupulous-studio-cli -- screenplay plan-schema
cargo run -p scrupulous-studio-cli -- screenplay apply-plan /tmp/draft.scrupulous /tmp/draft.scrupulous scene-plan.json
```

See the [AI screenplay authoring guide](docs/ai-authoring.md) for the structured input format and an edit/review loop.

The CLI connects Claude and ChatGPT to screenplay creation, structural analysis, scene drafting, and reviewed revision workflows through MCP. Agents can retrieve focused paragraphs and dialogue, notes and beats, production breakdowns, schedules, printed pages, and source versions. Discover tool contracts with `mcp tools`, call the same tools locally with `mcp call`, or use a persistent MCP server to continue working on saved revision copies. [MCP setup guide](docs/mcp.md)

### Debug file detection and import

```sh
cargo run -p scrupulous-studio-cli -- import-debug formats
cargo run -p scrupulous-studio-cli -- import-debug probe incoming.dat
cargo run -p scrupulous-studio-cli -- import-debug probe --mode all --details --as FinalDraft --as Fountain incoming.dat
cargo run -p scrupulous-studio-cli -- import-debug probe --fail-on-error incoming/*.fountain
```

The probe emits JSON with ordered adapter attempts, parser errors, the adapter that produced the editable document, and document counts. Path mode follows filename-based opening. Content mode ignores the filename, and adaptive mode records Studio’s adaptive import stages and the text-format signals it evaluates. Use `--mode all` to run all three on the same bytes. The path result appears in `automatic`, and the content and adaptive results appear in `alternate_modes`. PDF and scan probes can run OCR for each requested route.

Check `attempts` and `warnings` for rejected adapters and fallback imports. `parsed_adapter` records a parser that returned a document even if a later step failed. `failure_stage` identifies where the probe stopped, and `finalization` records any later element reclassifications and redundant `CUT TO:` removals. ZIP reports include the entry count and up to 20 part names. `--details` adds the first 20 paragraph types and positions, title-field and feature counts, known conversion limits, and source-specific findings for Fountain, Highland, FDX, and PDF when those adapters run. PDF findings include text extraction coverage, image presence, and source application hints.

Use `--as` to try a concrete adapter independently of automatic routing and its fallbacks. Repeat it to compare several adapters. `formats` lists adapter names and extensions. The probe accepts multiple files and `-` for stdin. `--fail-on-error` exits nonzero after printing the JSON if a file could not be read or any requested import failed. A recovered fallback counts as a successful import.

```sh
cargo run -p scrupulous-studio-cli -- import-debug compare original.fdx exported.fountain
cargo run -p scrupulous-studio-cli -- import-debug compare --after-as FormattedText --include-text exported.txt exported.txt
cargo run -p scrupulous-studio-cli -- import-debug compare --fail-on-diff expected.fountain actual.fountain
```

`compare` imports each file and aligns paragraphs by visible text, so one inserted paragraph need not shift every later match. It reports changes to editable text and formatting, element types, scene numbers, synopses, dual dialogue, omitted flags, subtitle timings, and title-page fields. Reports include counts and at most 100 paragraph changes with one-based positions. `--include-text` adds short previews of changed paragraphs. For large inputs that exceed the alignment budget, `alignment_limited` indicates that the comparison aligned the matching beginning and end and paired the remaining paragraphs by position. `--fail-on-diff` exits nonzero after printing the report when compared fields differ. Import failures also emit a report with the error for each side and exit nonzero.

```sh
cargo run -p scrupulous-studio-cli -- import-debug pdf-audit --anonymous --issues-only incoming/*.pdf
```

`pdf-audit` runs the live PDF importer once per input and reports native text, OCR results, lines selected for layout, and assembled element counts by source page. Findings identify pages with missing or suspicious text, unsuccessful OCR, or a discrepancy between layout and assembly. A finding can describe an expected condition, such as an image cover or a blank page. `--issues-only` keeps the complete totals and shows only pages with findings. `--anonymous` identifies inputs by argument order and omits paths. The audit stores no screenplay text, title values, or images. Use `--fail-on-error` for batch runs that should return a nonzero exit after writing the report if a file cannot be read or imported. Use `pdf-debug` when you need the original page evidence and text.

```sh
cargo run -p scrupulous-studio-cli -- import-debug fdx draft.fdx
cargo run -p scrupulous-studio-cli -- convert draft.fdx final-draft-12.fdx --to final-draft-12-native
cargo run -p scrupulous-studio-cli -- import-debug fdx-compare draft.fdx final-draft-12.fdx
cargo run -p scrupulous-studio-cli -- import-debug fdx-roundtrip draft.fdx
```

`fdx` reports the XML revision, native sections, paragraph types and IDs, cast, scene arc beats, Navigator tabs, Story Map lanes, import issues, and retained presentation records. `fdx-compare` compares XML sections and pairs screenplay paragraphs by position. It reports changes to text, element types, native text runs, dual dialogue, scene pages, and scene lengths.

`fdx-roundtrip` converts to the other FDX revision, reopens the result, and exports back to the original revision in memory. It reports both comparisons and the export issues. Use `--native-intermediate` to exercise the conversion without Scrupulous metadata or `--recalculate-fdx-scenes` to recompute scene measurements on return.

```sh
cargo run -p scrupulous-studio-cli -- import-debug highland draft.highland
cargo run -p scrupulous-studio-cli -- import-debug highland-compare draft.highland exported.highland
```

`highland` reports the selected TextBundle source, screenplay dialect, editor position, element counts, and additional archive parts. `highland-compare` checks exact archive and source bytes, compares part payloads relative to their bundle roots, and pairs editable paragraphs by position.

### Render offscreen snapshots

Render pixel-accurate screenshots directly from egui meshes at 2× Retina resolution:

```sh
cargo run -p scrupulous-studio-ui --example snapshot -- /tmp/light.png pages 1410 861 retina
cargo run -p scrupulous-studio-ui --example snapshot -- /tmp/dark.png pages-dark 1410 861 retina
cargo run -p scrupulous-studio-ui --example snapshot -- /tmp/title.png title 800 1122 retina
cargo run -p scrupulous-studio-ui --example snapshot -- /tmp/cards.png cards 1410 861 retina
cargo run -p scrupulous-studio-ui --example snapshot -- /tmp/storage-bins.png storage-bins 1410 861
cargo run -p scrupulous-studio-ui --example snapshot -- /tmp/board.png board-demo 1410 861 retina
cargo run -p scrupulous-studio-ui --example snapshot -- /tmp/scene-mapping.png scene-mapping-demo 1410 861
cargo run -p scrupulous-studio-ui --example snapshot -- /tmp/themes.png themes 1410 861 retina
```

This command regenerates the 1440 × 950 Pressroom screenshot shared by the README and user manual.

```sh
cargo run -p scrupulous-studio-ui --example snapshot -- docs/user-manual-assets/themes.png themes-light 1440 950 --theme=pressroom
```

### Run quality gates

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
../ScrupulousSandbox/scripts/test_all.sh
```

See [ScrupulousSandbox](../ScrupulousSandbox/README.md) for integration tests, fixtures, and targeted checks.

<br>

## Documentation

| Document | Focus |
|---|---|
| [docs/user-manual.html](docs/user-manual.html) | Detailed, illustrated guide to writing, planning, revisions, and export workflows |
| [docs/architecture.md](docs/architecture.md) | Layered workspace design, memory constraints, data schemas, and session lifecycle |
| [docs/clean-room.md](docs/clean-room.md) | Provenance statement, independent clean-room implementation, and reference sources |
| [docs/commands.md](docs/commands.md) | Full command catalogue, JSON parameters, and batch execution specifications |
| [docs/formats.md](docs/formats.md) | Native `.scrupulous` and `.scrupulous-project`, FDX preservation rules, Fountain syntax, and PDF specifications |
| [docs/pdf-import-debugging.md](docs/pdf-import-debugging.md) | PDF import debug JSONL schema, embedded assets, OCR stages, and reading workflows |
| [docs/parity.md](docs/parity.md) | Workflow coverage and intentional design limits |
| [docs/performance.md](docs/performance.md) | Virtualization benchmarks, 105-page stress tests, and timing measurements |
| [docs/validation.md](docs/validation.md) | 218 workspace unit/integration test suite, test runs, and test fixtures |
| [ATTRIBUTION.md](ATTRIBUTION.md) | Full open-source licenses, typography credits, audio provenance, and dataset sources |

<br>

## Status

Scrupulous is in active development with release **0.7.1**.

- **What works today:** Complete screenplay editing, multi-track outline lanes, index cards, beat board, scene mapping, typewriter mode with audio, names database (204k entries), rename character tool, appearances timeline, gender analysis, production revisions, scene numbering, page locking, title page editor, native FDX round-tripping, Fountain import/export, and PDF publishing.
- **Intentional limits:** Cloud collaboration, proprietary binary `.fdr` / `.fdxt` templates, Adobe Story `.astx` / `.stdoc` binary archives, and native platform print dialogs are deliberately out of scope for this release. All printing is handled via high-fidelity PDF output.

<br>

## License and credits

Scrupulous is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
Copyright &copy; 2026 Scrupulous-Studio contributors.

- **Fonts.** Scrupulous Screenplay and Screenplay Sans adapt Courier Prime and Courier Prime Sans. Scrupulous Novel and Novel Sans build on Libron. Scrupulous Academic adapts Tinos. All five families ship under the SIL Open Font License 1.1. [Font sources and design notes](../ScrupulousFonts/README.md) · [Bundled license](assets/fonts/OFL-Scrupulous.txt)
- **Audio.** Mechanical typewriter clips come from Graeme Gott's FocusWriter and retain their upstream GPL-3.0-or-later license. [Typewriter recording credits](crates/soundscapes/assets/sounds/README.md) · [Ambient recording credits](crates/soundscapes/assets/sounds/soundscapes/README.md)
- **Names Database:** The 204,574 name corpus is from [BeatPlugins](https://github.com/lparppei/BeatPlugins) and [Trelby](https://www.trelby.org/), licensed under the MIT License and GPL.
- **Sample Screenplay:** *Turning Over a New Leaf* is copyright &copy; Anthony Huben, used with permission.

The bundled CMUdict pronunciation indexes are derived from Carnegie Mellon
Pronouncing Dictionary. Their required redistribution notice is reproduced
below and is also kept in
[`crates/suggest/assets/cmudict/LICENSE.txt`](crates/suggest/assets/cmudict/LICENSE.txt).

> Copyright (C) 1993-2015 Carnegie Mellon University. All rights reserved.
>
> Redistribution and use in source and binary forms, with or without
> modification, are permitted provided that the following conditions are met:
>
> 1. Redistributions of source code must retain the above copyright notice,
>    this list of conditions and the following disclaimer. The contents of
>    this file are deemed to be source code.
> 2. Redistributions in binary form must reproduce the above copyright notice,
>    this list of conditions and the following disclaimer in the documentation
>    and/or other materials provided with the distribution.
>
> This work was supported in part by funding from the Defense Advanced Research
> Projects Agency, the Office of Naval Research and the National Science
> Foundation of the United States of America, and by member companies of the
> Carnegie Mellon Sphinx Speech Consortium. We acknowledge the contributions of
> many volunteers to the expansion and improvement of this dictionary.
>
> THIS SOFTWARE IS PROVIDED BY CARNEGIE MELLON UNIVERSITY ``AS IS'' AND ANY
> EXPRESSED OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
> WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
> DISCLAIMED. IN NO EVENT SHALL CARNEGIE MELLON UNIVERSITY NOR ITS EMPLOYEES BE
> LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
> CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE
> GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
> HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
> LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT
> OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

Scrupulous is an independent, clean-room implementation. Every icon is drawn programmatically in vector code.

## Animated screenplay player export

Create an offline, self-contained HTML player from a screenplay with `scrupulous-studio-cli export-animated INPUT OUTPUT_DIR`. The player includes a live reading-speed selector, system/light/dark themes, keyboard playback controls, scene navigation, and optional SubRip captions. For example, `scrupulous-studio-cli export-animated script.scrupulous player --wpm 150 --base-pause 0.8 --theme dark --lang en --srt` writes `index.html`, `style.css`, `script.js`, `cues.json`, and (with `--srt`) `screenplay.srt`; open `index.html` directly in a browser. `--wpm` defaults to 150, `--base-pause` to 0.8 seconds, `--theme` to auto, and `--srt` is off by default. The HTML language uses `--lang` when supplied, then the document's BCP 47 language metadata, then `en`. Character color overrides that miss the 4.5:1 threshold report the light and dark ratios; the player falls back to its theme palette where needed. The exporter also exposes typed Rust `ExportOptions`, including per-character color overrides and BCP 47 language selection.

Manual browser checklist: open the exported `index.html` in Chrome and Firefox; verify automatic cue advancement during playback, pause and resume, previous and next cue controls while playing, speed changes without restarting the current cue, hidden-tab pause, cue-by-cue progress and scene jump, system/light/dark themes, reduced-motion behavior, fullscreen where supported, mobile Settings disclosure, and keyboard-only operation (Space, arrow keys, Home, End, Tab, and visible focus).
