# Smart screenplay import

Text, Fountain and Markdown screenplay drafts can be recovered during import. The importer looks for corroborating screenplay structure before repairing AI-generated formatting. Other document adapters retain their native element types and use the shared contextual classifier for generic paragraphs.

## Supported repairs

- Remove enclosing screenplay code fences and structural Markdown heading, list and bold markers.
- Recover labels such as `Slugline:`, `Camera direction:`, `Speaker:`, `Speech:` and `Delivery direction:`, including labels on separate lines.
- Split inline turns such as `Alice (whispering): “Wait here.”`, `Bob — I will.` and `Dialogue (Alice): Hello.` into character, parenthetical and dialogue elements.
- Recover scene headings such as `Interior - Lab - Night`, `INT HOUSE - DAY` and numbered scene headings.
- Correct recognizable scene headings, camera directions, transitions and parentheticals assigned the wrong label.
- Infer speaker cues and dialogue from nearby speech, including sentence-case names, voice-over extensions and dialogue that starts with ordinary prose.
- Use I, we and you openings and contractions such as I’m, we’re and you’re as dialogue evidence near a speaker cue, including all-caps speech.
- Recognize sentence-case camera directions and normalize common transitions.

## Preview

Run the following command to inspect the recovered text and line-addressed changes without modifying the source file.

    scrupulous-studio-cli screenplay repair-preview draft.fountain

The command also accepts `-` for standard input. The JSON output contains `text`, `changes` and `total_changes`. Change details are limited to the first 1,000 entries. Line numbers refer to the original input.

Recovery requires supporting evidence and leaves ordinary prose and unrecognized formats unchanged. Explicitly typed paragraphs and text-offset annotations in native documents are preserved. Ambiguous lines may still need to be retagged in the editor. Highland source text is kept intact for annotation offsets. Keep the original file for comparison.

Pronouns alone do not turn action into dialogue. For example, “You see the door” can remain Action when no speaker cue establishes a speech turn.
