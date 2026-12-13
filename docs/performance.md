# Long screenplay performance

Measured on the local macOS machine with an optimized Rust build. The reproducible fixture contains **105 pages and 1,469 paragraphs**, including scene headings, action, dialogue, scene numbers and explicit page boundaries. It uses synthetic text and never opens a user's document.

## Resource lifetime and bulk editing update, 2026-10-31

Measured against the source at the start of this change, using optimized release binaries on the same local macOS machine. CPU values are medians of the run means from three alternating before/after runs, with no concurrent builds. The fixtures remain synthetic. These are CPU measurements, not GPU presentation times.

| CPU work | Before, mean | After, mean | Speedup |
|---|---:|---:|---:|
| Format the entire 105-page script in bold | 990.49 ms | 11.89 ms | 83.3× |
| 105-page edit with retained undo history | 0.71 ms | 0.47 ms | 1.5× |
| 105-page undo | 0.64 ms | 0.44 ms | 1.5× |
| 1,000-page warm frame | 3.01 ms | 1.48 ms | 2.0× |
| 1,000-page scrolling | 2.22 ms | 0.83 ms | 2.7× |
| 1,000-page typing | 18.47 ms | 15.54 ms | 1.2× |
| 1,000-page engine text edit | 5.96 ms | 4.53 ms | 1.3× |
| 1,000-page production warm frame | 3.17 ms | 1.58 ms | 2.0× |
| 1,000-page production scrolling | 2.40 ms | 0.90 ms | 2.7× |
| 1,000-page production typing | 28.14 ms | 25.69 ms | 1.1× |

Bulk formatting now commits once, rather than producing 1,365 document updates and pagination passes. Whole-script and multi-paragraph bold/italic/underline/strike, case changes, and element changes use atomic batches with one undo step. General commands and batches move the previous document into history instead of making a second full copy. Undo and redo move snapshots too. Each history stack caches snapshot size estimates and uses a deque, keeping its existing 64-entry/16 MiB policy (one oversized snapshot may be retained). Size accounting now includes derived and personal dictionaries, replacement rules, header/footer strings, and custom paragraph definitions.

Navigator rows build widgets only within the viewport. Middle ellipsis searches use logarithmically many font-layout queries instead of trying every shorter heading. Timeline scene and beat labels skip clipped rectangles. Pagination uses unordered lookup indices where order is irrelevant, avoids a duplicate scene-number map, and finds sentence boundaries by indexed search. Sentence grouping no longer scans every row for every sentence; an independent reference comparison covers Unicode uppercase expansion and narrow wrapping. Plain text edits avoid character vectors and redundant text copies, while revision edits preserve Unicode scalar offsets and page locks.

Paragraph editor state is now tied to the active document and viewport. Offscreen states are released except for the active caret and selection endpoints; switching, replacing, or closing a document clears registered paragraph states, even when identifiers are reused. egui's paragraph-local undo history is cleared because the document session already owns undo/redo. Ctrl/Cmd+Y now reaches the document redo stack as well. Document cache resets release proof-cache storage, measured page-height storage, and title textures.

### Ambient audio memory

The old `repeat_infinite()` adapter retains the decoded recording in a replay buffer. Ambient tracks use the `scrupulous-soundscapes-mp3` Layer III decoder, which reads ID3-tagged MP3 data a frame at a time and restarts from the compressed bytes. The short typewriter effects are predecoded WAV samples.

A standalone benchmark opens no audio device, uses each MP3's Xing/Info or VBRI frame count, and keeps all five sources alive together. Buffered mode retains a full decoded pass for every track; streaming mode retains only decoder state and the current frame. The benchmark reports the amount of decoded audio processed; measure peak resident memory separately for each mode with `/usr/bin/time -l`. This measures the benchmark process, not total desktop application memory.

```sh
cargo build --release -p scrupulous-studio-ui --example long_screenplay
cargo run --release -p scrupulous-studio-ui --example long_screenplay -- --bulk --history
cargo run --release -p scrupulous-studio-ui --example long_screenplay -- --pages=1000
cargo run --release -p scrupulous-studio-ui --example long_screenplay -- --pages=1000 --production --locked
```

Run the audio benchmark from the Studio workspace root.

```sh
cargo build --release -p scrupulous-soundscapes --no-default-features --features mp3 --example soundscape_memory
# On macOS, run the two modes separately to compare maximum resident set size:
/usr/bin/time -l target/release/examples/soundscape_memory --buffered
/usr/bin/time -l target/release/examples/soundscape_memory
```

Validation: eight added regression tests pass. The full workspace run has **469 passing tests, 16 failures, and one ignored test**. Every failure reproduces with the original implementation: 13 UI tests, the existing PDF revision-caption test, and two spelling tests. Library Clippy checks complete with existing warnings; strict workspace Clippy stops at pre-existing document lints, and native all-target Clippy also reports four existing test-only `panic!` violations. Formatting checks pass. The Page View snapshot was rendered and visually inspected.

## Production and scaling update, 2026-10-30

A third pass extended the measurement harness to 1,000 pages and production documents with nine revision sets, mixed revision ranges, and locked scene starts. The plain 1,000-page fixture has 13,999 paragraphs; the locked production fixture has 13,000. These results compare against the preceding optimized build, using three alternating runs per binary with no concurrent builds. Values are medians of the process-reported CPU means/p95s.

| CPU work | Previous build, mean | New build, mean | New build, p95 | Speedup |
|---|---:|---:|---:|---:|
| 1,000-page warm frame | 4.88 ms | 2.37 ms | 3.17 ms | 2.1× |
| 1,000-page production warm frame | 5.04 ms | 2.51 ms | 3.34 ms | 2.0× |
| 1,000-page production typing | 37.34 ms | 24.90 ms | 25.84 ms | 1.5× |
| 1,000-page production engine edit | 26.21 ms | 14.90 ms | 15.38 ms | 1.8× |

On the 105-page production fixture, typing improved from **4.00 ms to 3.09 ms** and engine edits from **2.20 ms to 1.48 ms**. Loading the 1,000-page production session improved from **98.64 ms to 83.04 ms**. The standard 105-page fixture measured 2.12 ms typing and 0.65 ms scrolling after this pass.

- Locked-page offsets are indexed once per pagination pass. Cached wrapping no longer scans every document lock for each paragraph, and cold wrapping uses the same index.
- Revision runs are constructed at annotation boundaries using UTF-8 slices. Character-to-byte tables are created only where Unicode requires them. Unstyled/hidden runs bypass display-map construction, and uppercase ASCII text borrows its source. The old glyph-by-glyph implementation is retained as an independent test reference.
- Range queries start at the first overlapping revision annotation. Page revision ordering and display policies retain the original behavior. Layout also moves line text into its output instead of allocating redundant copies, including justified and dual-dialogue lines.
- Character scene/dialogue statistics are gathered in one pass. Navigator and status controls share cached chapter data; chapter page labels use cached paragraph/page indices. Identical writer preferences skip pagination, while changed preferences advance the generation to refresh dependent caches.
- Zoom, pixel-density, and Writing/Page View changes reuse document analysis and update point-based height estimates. They no longer reconstruct paragraph groups, character names, scene numbers, and tags just because the display scale changed. Measured visible-page heights remain available when their inputs match.

Eight new regression tests cover revision runs, Unicode expansion, justification, dual dialogue, every revision display mode, full-draft boundaries, omissions, locked splits, indexed range queries, scene statistics with empty headings, chapter cache updates, preference updates, zoom, DPI, and view switches. A separate comparison verified **360 generated revision layouts against the original paginator exactly**. The full workspace has **445 passing tests, the same 12 pre-existing failures, and one ignored test**. Clippy completes for all targets in the changed document/layout/engine/UI packages with existing warnings; formatting checks pass.

Additional reproducible workloads:

```sh
cargo run --release -p scrupulous-studio-ui --example long_screenplay -- --production --locked
cargo run --release -p scrupulous-studio-ui --example long_screenplay -- --pages=1000
cargo run --release -p scrupulous-studio-ui --example long_screenplay -- --pages=1000 --production --locked
```

## Editing assistance update, 2026-10-30

A second pass profiled the editor after the pagination improvements below. It compared that build with the additional completion/proofing changes using the same 105-page fixture, alternating three runs per binary with no concurrent builds. Entries are medians of the process-reported means/p95s and measure CPU work.

| CPU work | Previous build, mean | New build, mean | New build, p95 | Speedup |
|---|---:|---:|---:|---:|
| Warm editor frame | 2.05 ms | 1.12 ms | 1.83 ms | 1.8× |
| Typing on the last page | 6.02 ms | 2.34 ms | 2.54 ms | 2.6× |
| Scrolling | 3.04 ms | 0.67 ms | 0.70 ms | 4.5× |
| Jump to last page | 3.89 ms | 0.87 ms | 1.12 ms | 4.5× |

Vertical split preview typing improved from **7.09 ms to 2.43 ms**, scrolling from **2.64 ms to 0.71 ms**, and warm frames from **3.06 ms to 1.19 ms**.

Profiling found 416 SmartType completion queries and 272 proofing checks during twelve typing frames. Those proofing checks contained only 38 distinct text strings. Unfocused editors were generating completion lists that they never displayed.

- Completion eligibility is checked before generating suggestions. The active editor reuses suggestions while its document, generation, paragraph kind, text, and SmartType settings match. Tab completion uses that same cached result.
- Proofing results are shared by exact text, proofing context, and parenthetical behavior. Settings, custom dictionaries, dictionary generation, and character-name changes invalidate the cache. Character names are included because they affect which spelling marks are displayed.
- The proof cache retains at most 2,048 entries and 8 MiB of estimated text/issue data. FIFO eviction replaces the previous whole-document membership scan, which could repeatedly scan thousands of paragraphs without actually bounding the number of cached entries. Oversized individual results are displayed without being retained.
- Input equality is checked alongside the content hash, preventing hash collisions from returning unrelated proofing marks.

Six new regression tests cover completion reuse, edits/undo/settings changes, inactive and modal editors, proofing context separation, cache invalidation, eviction, memory bounds, and collision handling. The full workspace run has **437 passing tests, the same 12 pre-existing failures, and one ignored test**. UI Clippy completes for all targets with existing warnings; formatting checks pass.

## Pagination update, 2026-10-30

The same 105-page fixture was measured with the original and updated optimized binaries, alternating three runs of each with no concurrent builds. Values below are the medians of the mean and p95 reported by those three process runs. These measurements cover CPU frame work, not GPU presentation time.

| CPU work | Before, mean | After, mean | After, p95 | Speedup |
|---|---:|---:|---:|---:|
| Warm editor frame | 3.08 ms | 2.03 ms | 2.66 ms | 1.5× |
| Typing on the last page | 16.07 ms | 6.02 ms | 6.84 ms | 2.7× |
| Scrolling | 3.90 ms | 2.95 ms | 4.17 ms | 1.3× |
| Jump to last page | 4.97 ms | 3.93 ms | 4.94 ms | 1.3× |
| Engine text edit | 9.70 ms | 0.61 ms | 0.66 ms | 15.9× |

With a vertical split preview, typing improved from **17.24 ms to 7.19 ms**, warm frames from **4.02 ms to 3.07 ms**, and scrolling from **3.53 ms to 2.60 ms**.

The editing session now retains a `PaginationCache`. Each paragraph reuses wrapped source rows, sentence boundaries, sentence groups, and lazy sentence-reflow measurements while its text, wrapping columns, case transformation, dialogue behavior, and locked-page offsets match. Inputs are compared directly. Page positions, continuation markers, styles, and revision visibility are still resolved on each pagination pass. Removed or unused entries are released, and oversized hash tables shrink when the document becomes smaller.

Page-edge sentence splits use copy-on-write rows so they cannot modify the shared cached analysis. Element formatting borrows document definitions instead of cloning their strings in layout and metric loops. The editor also reuses scene/page indices and word counts, and calculates Document/Scene/Chapter Stats only while their popovers are open.

Five new regression tests cover reuse and eviction, Unicode, custom elements, novel indentation, paper sizes, scene numbering, locked-page offsets, revisions, page-edge sentence reflow, speaker changes, and session undo/redo. A separate compatibility check compared 800 generated layouts with the original paginator; all matched exactly.

Validation: 431 workspace tests passed, 12 existing failures were reproduced with the original code, and one test was ignored. The failures are ten UI tests, `scrupulous-studio-formats::pdf_import::tests::revision_captions_ignore_unrelated_cover_debris`, and `scrupulous-studio-proof::tests::spelling_recognized`. Clippy completes for all targets in the four changed document/layout/engine/UI packages with existing warnings. Workspace Clippy remains blocked by two existing `expect_used` violations in `apps/scrupulous-studio-cli/src/main.rs`.

## Earlier measurements

The following measurements and optimization notes predate the October 30 update and use earlier baselines.

| CPU work | Baseline, mean | Optimized, mean | Optimized, p95 |
|---|---:|---:|---:|
| Warm editor frame | 321.45 ms | 0.94 ms | 1.08 ms |
| Typing on the last page | 329.17 ms | 10.33 ms | 10.83 ms |
| Scrolling | — | 1.00 ms | 1.05 ms |
| Jump to last page | — | 1.16 ms | 1.45 ms |
| Engine text edit | 19.64 ms | 8.65 ms | 8.86 ms |
| Session load (105 pages) | 33.82 ms | 16.96 ms | — |

With a vertical split preview, warm frames average ~1.1 ms, typing ~10.3 ms and scrolling ~1.0 ms. Memory usage has been substantially reduced from >300 MB down to ~117 MB RSS on full desktop launch, and idle CPU consumption drops to near-zero when unfocused or between cursor blink phases (0.11s user CPU over multi-second smoke test).

### Key Architecture Optimizations

1. **Zero-Overhead Idle & Focus-Aware Cursor Repainting**:
   - Cursor blinking schedules repaints using exact phase transitions (`next_blink_delay`) instead of continuous 25–120 ms busy loops.
   - Background desktop tick polling has been eliminated when idle, allowing macOS (especially Apple Silicon laptops) to enter low-power sleep states.
   - Cursor blink repaints are completely suppressed when the application window or editor is unfocused.

2. **Zero-Copy In-Place Keystroke Engine Fast Path**:
   - `Session::execute` bypasses full-document cloning, duplicate ID validation, 1,469-paragraph deep equality checks, and old-document teardown on `Command::SetText`. Edits paragraph text directly in-place and paginates in ~8.6 ms.

3. **High-Efficiency Text Layout & Rendering**:
   - `layouter` fast-path: For plain paragraphs without markdown formatting (`*`, `_`, `~`), tags, revisions, or active split selections (over 95% of screenplay paragraphs), text is appended to `LayoutJob` in a single O(1) call, eliminating character-by-character loops and 9 inner vector searches per glyph.
   - `display_source` and `display_revisions` allocation avoidance: plain paragraphs without uppercase transform or revisions use `None`, avoiding vector heap allocations on every visible paragraph.

4. **Zero-Allocation Layout Engine & Linear Line Wrapping**:
   - `DisplayMap`: Evaluates case transformation lazily via `Cow::Borrowed` and `None` mapping for non-uppercase elements (Action, Dialogue, Parenthetical), avoiding sequential integer vector allocations across all 1,469 paragraphs.
   - `source_rows`: Wraps text directly without allocating `Vec<char>` or intermediate `chunk: String` for unlocked paragraphs. Replaced quadratic $O(N^2)$ character counting with incremental linear tracking.
   - `finish_revisions()` short-circuits immediately when no revisions exist.

5. **Dirty-Checked Viewport Title & Native Menu Sync**:
   - Desktop UI only dispatches `ViewportCommand::Title` when the window title actually changes (`last_title`).
   - Native macOS AppKit menu synchronization is guarded by a fast 64-bit state signature (`menu_sync_hash`), eliminating ~70 Muda/AppKit Objective-C inspections per frame when idle, scrolling, or typing.

6. **RAM Footprint Reduction**:
   - `names.rs`: Eliminated over 204,000 heap-allocated lowercase search strings by evaluating case-insensitive prefixes directly against string slices.
   - `wordnet.rs`: Stored compact static references for character name info, eliminating 450,000+ small heap allocations.

7. **Writing and Proofing Cache**:
   - `WritingCache`: Caches `page_groups`, `scene_numbers`, `script_chars`, and paragraph height measurements across frames. Unchanged frames skip re-hashing all 1,469 paragraphs.
   - `ProofCache`: Caches spell/grammar check results per paragraph using a 64-bit content hash and dictionary generation counter, avoiding running dictionary and tokenizer scans on visible, unchanged paragraphs.
   - Single-pass `scene_numbers()` and `character_names_lowercase()` in `crates/doc` eliminate redundant whole-document body scans.

8. **Per-Frame Render Allocation Elimination**:
   - `pages()`: Page lines, runs, and layout structures are borrowed immutably directly from `session.layout.pages[page_idx]`, replacing whole-`Page` clones per visible page per frame and deferring paragraph selection on click.
   - `writing()`: Replaced whole-page paragraph vector clones (`page_paras: Vec<Paragraph>`) with a 24-byte `ParaMeta` vector and lazy single-paragraph extraction only when drawing that specific editor.
   - `render_paragraph_editor`: Borrows `&[Revision]` slices directly instead of cloning the revision list per visible paragraph.
   - Derived `Copy` on `TextStyle` for zero-allocation bitwise style passing.

Run the measurement:

```sh
cargo run --release -p scrupulous-studio-ui --example long_screenplay
cargo run --release -p scrupulous-studio-ui --example long_screenplay -- --split
cargo run --release -p scrupulous-studio-ui --example long_screenplay -- --output=target/long-screenplay.scrupulous
```

