# Smart screenplay import

Text and Fountain imports recognize common patterns in AI-generated drafts. The shared importer also uses contextual classification for generic paragraphs from other document formats.

## Recognized patterns

- Labeled elements such as `Scene: INT. LAB - NIGHT`, `Shot: Close on the monitor`, `Character: Alice`, and `Dialogue: I can see it.`
- Title-case speaker names followed by plausible speech, including names with `(V.O.)` or `(O.S.)` extensions.
- Sentence-case camera directions such as `Close on the monitor` and `Wide shot of the lab` when a scene heading is present.
- Parentheticals and dialogue following a detected character cue.

Labels require supporting evidence from other screenplay labels. A lone colon in prose is left alone. Explicitly typed paragraphs and paragraphs with text-offset annotations are protected from label rewriting. Ambiguous text may remain as Action and can be retagged in the editor.

Import creates an editable document. Keep the source file if you need to compare the recovered formatting with the original.
