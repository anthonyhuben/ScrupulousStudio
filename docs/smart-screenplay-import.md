# Smart screenplay import

Text, Fountain and Markdown screenplay drafts can be recovered during import. The importer looks for corroborating screenplay structure before repairing AI-generated formatting. Other document adapters retain their native element types and use the shared contextual classifier for generic paragraphs.

## Supported repairs

- Remove enclosing screenplay code fences and structural Markdown heading, list and bold markers.
- Recover labels such as `Slugline:`, `Camera direction:`, `Speaker:`, `Speech:` and `Delivery direction:`, including labels on separate lines.
- Split inline turns such as `Officer (whispering): “Wait here.”`, `Driver — I will.` and `Dialogue (Officer): Hello.` into character, parenthetical and dialogue elements.
- Recover scene headings such as `Interior - Lab - Night`, `INT HOUSE - DAY` and numbered scene headings.
- Correct recognizable scene headings, camera directions, transitions and parentheticals assigned the wrong label.
- Infer speaker cues and dialogue from nearby speech, including sentence-case names, voice-over extensions and dialogue that starts with ordinary prose.
- Use I, we and you openings and contractions such as I’m, we’re and you’re as dialogue evidence near a speaker cue, including all-caps speech.
- Recognize sentence-case camera directions and normalize common transitions.

## Element wording files

The importer and screenplay contextual autocompletion share a separate folder for each element in
[`screenplay_patterns`](../crates/switcher/src/formats/text/screenplay_patterns).
The folders cover action, character cues, dialogue, parentheticals, scene headings,
shots and transitions. The `section` folder holds act breaks, teasers and other
section markers. Each folder contains UTF-8 files from `A` through `Z` and an
`Other` file for entries beginning with a nonletter. For example,
`action/action_A.txt` contains action entries beginning with A. Empty files
are available for letters without entries.

The lists contain over 10,000 entries. Each entry occupies one line. Lines beginning with `#` are comments.
Bracketed section names identify how the detector uses
the phrases. For example, action has separate subject, opening and verb lists.

Edit the file matching the first character of the entry and keep it under the
appropriate bracketed section. Rebuild the application to include the changes.
Keep character entries to generic roles. Speaker identities are
inferred from the current document. Dialogue wording is evidence near a cue.
The short reply list also covers standalone replies without punctuation.
Action wording helps prevent descriptive sentences from becoming dialogue.
Scene heading time entries also support recovery of nonstandard slugs.
Character cue extensions support combinations such as `(V.O.) (CONT'D)`.
Shot fragments such as `BACK ON THE CLOCK` require compact uppercase formatting.
Relative time headings such as `THE NEXT MORNING` are recognized in uppercase.
Parenthetical reaction phrases are kept in a separate section from delivery cues.
The files also separate movement, expression and environmental action, dialogue
questions and requests, camera framing and movement, and transition variants.
Speaker roles can combine generic modifiers and location qualifiers.
The wording includes patterns informed by the local shooting scripts, using
generic roles and pronouns rather than character names. Explicit camera
directions also support sentence case.

An uppercase location and time without an interior/exterior prefix can be
recovered as a scene heading when another slug or a speaker turn corroborates
the screenplay context. The importer preserves the location and time as written.
Section markers such as `ACT TWO` and `END OF TEASER` import as centered text.

## Line confidence

The repair preview includes a `lines` array with original line numbers, text,
suggested elements, confidence levels and ranked scores for all seven elements.
Each score includes its supporting evidence. Uncertain lines also include
`context_needed` describing what could distinguish the alternatives.

Scores range from 0 to 100 and represent heuristic support, not calibrated
probabilities. Suggestions can differ from applied repairs. Blank and protected
lines have no scores. The preview assesses at most 10,000 lines and reports
`total_lines` and `assessment_truncated` when the limit is reached. Inputs over
100,000 lines are left unassessed.

## Evaluating local scripts

An optional ignored test measures precision and recall after removing the
original element types from local Scruple files. Set
`SCRUPULOUS_SCREENPLAY_CORPUS` to a directory containing `.scrupule` files and run

    cargo test -p scrupulous-switcher --lib evaluate_untyped_screenplay_elements -- --ignored --nocapture

The test prints aggregate counts and generic prefixes only. The source files
remain unchanged. These results measure recovery on the supplied scripts and
do not establish accuracy on unseen screenplay styles.

## Preview

Run the following command to inspect the recovered text and line-addressed changes without modifying the source file.

    scrupulous-studio-cli screenplay repair-preview draft.fountain

The command also accepts `-` for standard input. The JSON output contains `text`, `changes` and `total_changes`. Change details are limited to the first 1,000 entries. Line numbers refer to the original input.

Recovery requires supporting evidence and leaves ordinary prose and unrecognized formats unchanged. Explicitly typed paragraphs and text-offset annotations in native documents are preserved. Ambiguous lines may still need to be retagged in the editor. Highland source text is kept intact for annotation offsets. Keep the original file for comparison.

Pronouns alone do not turn action into dialogue. For example, “You see the door” can remain Action when no speaker cue establishes a speech turn.
