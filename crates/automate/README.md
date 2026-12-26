# Scrupulous-Automate

Automate is the Studio workspace crate for local AI workflows in the desktop app. It powers Video Review and the AI-Assisted Workstation. [Video Review in Studio](../../README.md#video-review)

Quick Query and Video Review verify model files before caching them. Writing and video inference run locally, and video frames stay on the device. Existing Video Review projects and cached models work with the desktop app.

## Quick Query

The desktop editor can optionally answer short factual questions with
[Qwen2.5 0.5B Instruct](https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF)
(Q4_K_M, 491 MB, Apache-2.0). Enter `/fact settings` to enable the model and
choose **Download model**. Scrupulous verifies the download before caching it.
Each answer runs offline and uses only the question on the slash line.
Disabling the model leaves the downloaded weights available for later use.

The editor’s [offline Quick Query commands](../../docs/user-manual.html#quick-query)
work independently of the model. Try `/all quiet`, `/compare drift`,
`/consensus quiet`, `/sense 2 bank` or `/browse moon`. Use `/sound night` for
wordplay across CMUdict and Wiktionary. CMUdict supplies the syllable filter
for `/rhyme 2 design` and phrase counts for `/syllables a quiet night`.
The bundled source, build recipe, and
redistribution terms are documented in
[`crates/suggest/assets/cmudict/README.md`](../suggest/assets/cmudict/README.md).

## AI-Assisted Workstation

With a screenplay open in Writing View or Page View, choose **View > AI-Assisted Workstation**. Click **Local writing model** at the top to collapse or expand the model controls. You can switch between **Compose** and **Chat** with the section collapsed. The AI Workstation uses Scruple v1 JSON Lines for model drafts and screenplay context. Each paragraph is one JSON object after the header. Read the [Scruple format guide](../../docs/scruple.md) and [CLI authoring guide](../../docs/ai-authoring.md#write-or-revise-with-scruple) for the record schema and workflow.

Scene drafts, revisions, and chat replies appear as the local model writes. Turn on **Second Pass** to have the model review its first result against the original request and produce a revised version. Use **First Pass** and **Second Pass** on the finished result to compare and use either version. If you cancel while the second pass is running, the workstation keeps the completed first pass.

In **Chat**, choose **This screenplay** to discuss the scene at the cursor and relevant excerpts, or **General storytelling** for a separate conversation. The workstation keeps each conversation during the session and sends recent exchanges that fit the local model’s context window.

For a question about a long scene, Chat looks for a passage matching the latest question, using the cursor and previous question to break ties. It labels partial excerpts and carries the speaker name across a cut where possible. Ask about a specific scene number, prop or line for a more focused answer.

For replies with two passes, the version you select is the one included in future chat context.

Choose **Attach Markdown…** to add local UTF-8 Markdown files to the next message, up to 24 KiB total. With files attached and the message field empty, **Send** asks for a summary. The message and files must fit the selected model’s context window. Attachments stay on your device.

Use **Insert into screenplay** on a message to add editable text after the selected paragraph or place a complete Scruple scene after the current scene. **Save Markdown…** saves that message to a file you choose.

In **Compose**, attach UTF-8 Markdown files as genre and tone notes, a scene description, or character descriptions. You can also type scene or revision instructions in the panel.

**Use screenplay continuity** is on by default in Compose. When drafting at the end, Studio can include the last visible scene’s ending. When inserting between scenes, it can include the next opening beat so the draft can set it up. For drafts and revisions, Studio summarizes earlier dialogue rhythm for up to four relevant speakers using line lengths, questions, pauses and sentence patterns. These are loose suggestions. Turn continuity off to omit automatic context while keeping your selected scene, explicit references, notes and instructions.

**Enhanced Reasoning** in Compose applies to **Draft new scene**, **Write scene from outline** and **Revise scene**. The setting follows each open screenplay during the session. Paragraph edits, outlines, brainstorming, Chat and Quick Query keep their existing workflows.

| Mode | What happens |
| --- | --- |
| **Fast** | Start writing immediately, without a planning pass or native thinking. |
| **Balanced** (default) | Sketch an opening, turn and ending, or identify the changes and passages to keep in a revision. Write from that plan. |
| **Deep** | Check intent, continuity and the required outcome. Plan, draft, critique the draft against the brief, then rewrite it. A complete rewrite opens first. Use the pass selector to compare versions. |

Fast and Balanced honor the separate **Second Pass** checkbox. Deep includes the rewrite automatically. Cancelling during critique or rewriting keeps the first draft. A short context window can limit preparation or review. Studio reserves space for the writing first and keeps one draft if two will not fit.

**Native thinking** runs once during preparation when the loaded model supports it. Auto allows up to 128 tokens in Balanced and 384 in Deep. Choose 128, 256, 512 or 1,024 tokens to set a ceiling. Choose **Off** to keep structured planning without native thinking. Smaller budgets reduce the wait. The worker checks the model template and token vocabulary and shortens the budget when space is tight. It closes the thinking block before starting structured output.

The status line shows the current stage. Only screenplay drafts appear in the preview. Thinking tokens, working notes and critiques stay in the local worker and leave Scene Mapping unchanged.

For a compact draft, choose **Limit new scene to 8 beats**. Each visual paragraph or speech counts as one beat, including its cue and optional parenthetical. The limit applies to both passes of a new draft. A model can still miss the ending, so check the last beat.

For a narrow edit, place the cursor in an Action or Dialogue paragraph in the target scene, enter a direction such as “Make this sound like a warning without naming the danger”, and choose **Revise paragraph**. The model receives the selected paragraph, nearby text and the speaker when available. Compare the original and revision, then choose **Replace paragraph**. The edit preserves the paragraph type and ID and leaves the rest of the scene untouched. It can be undone in one step.

Studio counts tokens with the selected model. It leaves out optional context in whole sections to make room for the writing and any second pass. Long revisions can use more output space when available. If the window can fit only one response budget, Studio keeps the first pass and explains why it skipped refinement. For shorter requests, the model sees the request again during refinement. Studio flags repeated lines in new drafts, unchanged revisions and output limits for the model to review when space permits. If the required material alone is too large, shorten it or select a larger context window.

Turn on **Use scene plan** to include the selected scene’s Index Card summary, Scene Mapping fields, and linked Beat Board notes. **Add scene reference…** includes another scene’s summary and a short Scruple excerpt. Click a reference to jump to that scene while keeping the writing target selected.

Choose a scene and select **Outline scene** to generate an editable plan. The model uses the scene, neighboring scenes, existing mapping and linked beats, and the story arc when available. The outline identifies the character's immediate intention, the obstacle, and the reaction, then develops entry pressure, tactics, turns, a decisive choice, and the exit state across three acts. Review or edit the fields and choose **Apply to Scene Mapping**. Applying preserves the board position and can be undone. If the scene or its mapping changed during review, generate a fresh outline.

Select **Write scene from outline** to draft the selected scene body using its mapped intention, obstacle, reaction, and available act beats. Review the screenplay preview before replacing the body. **Second Pass** also supports outlines.

For alternatives, select an **Intention**, **Obstacle**, or **Reaction** brainstorm focus and choose **Brainstorm**. The model offers three directions based on the selected scene and any available plan. Choose **Use idea** to include one direction in a subsequent outline, draft, or revision.

**Draft new scene** prepares one scene for insertion after the target or at the end of the screenplay. When you select a preceding scene, its ending supplies continuity. A one-line premise is enough, and the prompt asks the model to invent missing details. **Revise scene** keeps the selected heading and asks for targeted changes to the scene body. For a narrow revision, specify which line or beat to change and what to keep. The model is asked to copy unaffected passages verbatim. Both prompts give your brief priority. The editable preview validates the selected format before you apply the scene as one undoable edit. The workstation keeps notes and uncommitted previews with each open screenplay during the current session.

The workstation puts background references before the target scene and writing instructions. Its examples show one heading for a new scene and just the body for a replacement. **Second Pass** checks a draft for continuity, compares a revision with the original and requested changes, or checks a scene against its outline. Review the result before applying it, especially when exact wording matters.

During both Compose passes, the local model follows a grammar that keeps the heading separate from the body and pairs speaker cues with dialogue. Chat remains free to answer in prose. Studio opens a complete, valid second pass by default in Deep mode or when the first pass is incomplete or invalid.

The **Screenplay** view shows the draft with indented dialogue and a word count. Select **Edit Scruple** to change the source. The preview updates from those edits. A draft that fails validation opens in the source editor. Page lengths are approximate. Check the ending if the model reaches its output limit.

Before showing a draft, the workstation can recover Scruple records from JSON arrays, missing headers, and common speaker and dialogue formatting mistakes. If a revision repeats the locked heading, the workstation removes it when it matches the target. A different heading stays in the preview for correction. Check the editable preview before applying the scene.

For generated scenes, the workstation uses the screenplay's page width to target 1–4 wrapped lines per Action block, with a goal of 1–6 sentences. Each block describes one shot or continuous visual beat with concrete details and specific, active verbs. Dialogue should reflect the speaker's point of view and state of mind in the moment, with distinct vocabulary, rhythm, and tactics for each character. Parentheticals stay within two wrapped lines and are limited to brief delivery directions; physical behavior and longer directions go in Action. Action uses literal description and spaced hyphens (` - `), and character ages appear in Action.

| Model | Focus | Quantization | Download | Context |
| --- | --- | --- | ---: | ---: |
| [Huihui Qwythos 9B Claude Mythos](https://huggingface.co/huihui-ai/Huihui-Qwythos-9B-Claude-Mythos-5-1M-abliterated-GGUF) | Long-context creative writing and scene revision | Q4_K | 5.78 GB | 65,536 tokens |
| [Huihui Qwen3.5 Opus 4B](https://huggingface.co/mradermacher/Huihui-Qwen3.5-4B-Claude-4.6-Opus-abliterated-GGUF) | Compact reasoning model for scene outlines and revisions | Q4_K_M | 2.71 GB | 8,192 tokens |

The picker lists models estimated to fit within total physical RAM, allowing room for inference buffers, the operating system, and the editor. Writing model downloads are capped at 10 GB per preset. The workstation prefers a compatible cached model and otherwise selects the compatible preset with the smallest download. After the verified download, generation runs offline and screenplay text and notes stay on the device.

Studio’s Switcher crate provides timed-text parsing, document conversion, and PDF/image OCR. [Switcher](../switcher/README.md)

Studio’s Playback crates provide the MP4 and MKV container readers and H.264 decoding. [Playback codecs and containers](../playback/README.md)

Automate requires Rust 1.95 or newer, CMake, a C++ compiler, and libclang. Run `cargo test --locked -p scrupulous-automate` from the Studio workspace root. [Studio build requirements](../../README.md#get-started)
