# Interface and workflow assessment

Status: release 0.4, 2026-10-13. Current references are modern screenplay editor light-mode and title-page screenshots. The earlier midnight reference guides dark surfaces. Complete feature, pixel and pagination parity with proprietary software is not claimed.

| Reference or workflow | Implementation | Practical limits |
|---|---|---|
| Window title, toolbar, centered paper | Reference positions, functional window controls, original vector icons | Scrupulous Mono replaces other fonts by user requirement; no vendor icon assets |
| Outline Editor and ruler | Two outline lanes, linked beats, clickable page ruler/scene strip, timeline zoom | Derived from current document; no advanced outline editing or timing curves |
| Writing editor and Elements | Distinct Normal/Page surfaces, flat edges and page gaps or break lines; direct typing, Tab/Enter, selection, clipboard, undo/redo, proofing and SmartType | Editing keeps whole paragraphs together, so a paragraph that spans printed pages can enlarge its editor sheet; generated continuation lines are shown in the preview/PDF |
| Margin ruler and script zoom | Fixed inch ticks, active element indent indicators, show/hide, 60–500% presets, responsive Fit Width and horizontal scrolling | Indents are edited through Elements settings; no draggable per-paragraph margin overrides |
| Split and Views | Vertical/horizontal editor with preview; Normal, Page, Cards, Board, Stats and Projects | Second pane is read-only |
| Show/Hide Controls | Outline, focus, and theme controls; streamlined canvas without side panels | No storyboard thumbnails or advanced filtering |
| Light and dark | Chrome, paper, panels, menus, cards, board, reports and title editor | PDF uses print colors |
| Title Page | Dedicated paper editor, centered credits/source, bottom contact/date, styles, four alignments, zoom, close/Esc | Fixed semantic fields/positions and whole-field formatting |
| Title images | PNG insertion, preview, removal, native save and PDF | One centered image; private FDX metadata rather than vendor image objects |
| Title Print | Single-page PDF with embedded Scrupulous Mono | Print-to-PDF; no system printer dialog |
| Writing Stats and sprint | Current document scene/character reports, word progress and timer | No vendor charts or global writing history |
| Table Read | Local system voice playback, per-character voice choices, narration filters, editor-following line and estimated word highlight | Windows/macOS use installed system engines; Linux requires `espeak-ng` or `espeak`; browser playback is unavailable |
| Collaboration / Dictation toolbar guidance | Local comments and system-input guidance | No cloud session or integrated speech recognition; placeholder menu entries are removed |
| Beat Board / Index Cards | Square full-color cards; blue scene headings, page labels, red dividers; Script/Summary views, 1–9 columns, inline edits, drag reorder; gridded Beat Board with zoom, snapping, context colors, inline typing and scene links | No vendor board format, flow lines, board images, resizable beats or page-goal ranges; board pan uses scrollbars |
| No-document lifecycle | Welcome screen at launch/after close; separate Close Document and Quit, New/Open/reopen, inactive document controls, save/discard/cancel and failed-save retention | The welcome window remains visible while the app runs |
| macOS menu bar | Native AppKit menus, Command shortcuts, current-view/theme checkmarks, state-dependent actions and protected close/quit | Windows/Linux and offscreen rendering use in-window menus |
| Save and recovery | Default .scrupulous-project workspace, mode-specific .scrupulous family files, atomic saves, 15-second recovery | No cloud sync |
| FDX | Direct read/edit/save, retained XML, native ScriptNotes and anchored production tags, dual-dialogue groups, title styles, and element formatting | Tested with Final Draft 12.0.11 files. Direct Final Draft 13 validation remains pending. External editors can remove private extension data. |
| Pagination / dual dialogue | Shared preview/PDF, Letter/A4/Legal/A5/B5, continuations | Pagination differs from other applications; limited long-dual continuation rules |
| Revisions / numbers / omissions | Text ranges, deletion marks, revision sets and display filters, colored/full drafts, PDF options, scene-number settings, stored omissions, page locking and tools, native production FDX | No Word-style accept/reject or deleted-text review; authoring retains whole paragraph blocks, while preview/PDF use exact locked pagination; native paper RGB can be normalized by external tools |
| Production / projects | Libraries, categories, archives, properties, tags, versions, schedules and CSV | Earlier Adobe Story workflows retained; no multi-script scheduling or actor database |
| Fountain | Core elements, title metadata and unresolved notes | No title styles/images or full production data |
| Legacy formats | FDX, Fountain and Scrupulous supported | FDR, FDXT, ASTX and STDoc unsupported |

Adobe Story remains a historical source for production workflows. The current primary writing and title-page interfaces follow modern screenplay reference layouts.
