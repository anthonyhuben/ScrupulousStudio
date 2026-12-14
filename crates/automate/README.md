# Scrupulous-Automate

Automate is the Studio workspace crate for local AI workflows in the desktop app. It powers Video Review, the AI-Assisted Workstation, and local subtitle transcription. [Video Review in Studio](../../README.md#video-review)

Quick Query and Video Review verify model files before caching them. Subtitle transcription weights are downloaded only after you choose a model and quantization, then stay on this device for offline use. Writing and video inference run locally, and video frames stay on the device. Existing Video Review projects and cached models work with the desktop app.

## Quick Query

The desktop editor can optionally answer short factual questions with
[Qwen2.5 0.5B Instruct](https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF)
(Q4_K_M, 491 MB, Apache-2.0). Enter `/fact settings` to enable the model and
choose **Download model**. Scrupulous verifies the download before caching it.
Each answer runs offline and uses only the question on the slash line.
Disabling the model leaves the downloaded weights available for later use.

## AI-Assisted Workstation

With a screenplay open in Writing View or Page View, choose **View > AI-Assisted Workstation**. Click **Local writing model** at the top to collapse or expand the model controls. You can switch between **Compose** and **Chat** with the section collapsed. The AI Workstation uses Scruple v1 JSON Lines for model drafts and screenplay context. Each paragraph is one JSON object after the header. Read the [Scruple format guide](../../docs/scruple.md) and [CLI authoring guide](../../docs/ai-authoring.md#write-or-revise-with-scruple) for the record schema and workflow.

## Local Subtitle Transcription

In **Subtitle Editor**, choose **View > Local Subtitle Transcription** to open the side panel. Add a video or audio file, choose **Parakeet Ultra** or **Cohere Transcribe 2.0**, and download Q4 or Q8 weights when you are ready. Model weights are optional, stored under the Scrupulous application data folder, and can be used without a network connection after download. Cohere offers verbatim and clean transcript styles. Timed results can be added to the open subtitle track.

Media audio is decoded in-process with the bundled Rust audio demuxers and decoders; the transcription path does not call FFmpeg. Video files are read for their audio track. Unsupported container or audio codecs are reported in the panel.

The local inference executable is `transcribe-cli` from [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), following the inference workflow used by Transliterate. Building the desktop app with Cargo automatically builds this engine when it is missing and places it beside the app binary. The first build needs network access to fetch the upstream source, plus CMake and a C++ compiler. Release packages include the engine and its license notices. To build it separately, use `scripts/build-transcription-engine.sh` on macOS or Linux, or `scripts/build-transcription-engine.ps1` on Windows. The app also checks `SCRUPULOUS_TRANSCRIPTION_ENGINE`, an adjacent `transcribe-cli`, `Contents/Resources/binaries/transcribe-cli` in a macOS app bundle, and `PATH`.

Scene drafts, revisions, and chat replies appear as the local model writes. Turn on **Second Pass** to have the model review its first result against the original request and produce a revised version. Use **First Pass** and **Second Pass** on the finished result to compare and use either version. If you cancel while the second pass is running, the workstation keeps the completed first pass.

In **Chat**, choose **This screenplay** to discuss the scene at the cursor and relevant excerpts, or **General storytelling** for a separate conversation. The workstation keeps each conversation during the session and sends recent exchanges that fit the local model’s context window.

For replies with two passes, the version you select is the one included in future chat context.

Choose **Attach Markdown…** to add local UTF-8 Markdown files to the next message, up to 24 KiB total. With files attached and the message field empty, **Send** asks for a summary. The message and files must fit the selected model’s context window. Attachments stay on your device.

Use **Insert into screenplay** on a message to add editable text after the selected paragraph or place a complete Scruple scene after the current scene. **Save Markdown…** saves that message to a file you choose.

In **Compose**, attach UTF-8 Markdown files as genre and tone notes, a scene description, or character descriptions. You can also type scene or revision instructions in the panel.

Turn on **Use scene plan** to include the selected scene’s Index Card summary, Scene Mapping fields, and linked Beat Board notes. **Add scene reference…** includes another scene’s summary and a short Scruple excerpt. Click a reference to jump to that scene while keeping the writing target selected.

With a scene plan available, **Brainstorm obstacles** uses it to suggest three ways the scene’s conflict could escalate. Choose **Use idea** to carry one direction into **Draft new scene** or **Revise scene**.

**Draft new scene** prepares one scene for insertion after the target or at the end of the screenplay. When you select a preceding scene, its ending supplies continuity. A one-line premise is enough, and the prompt asks the model to invent missing details. **Revise scene** keeps the selected heading and asks for targeted changes to the scene body. Both prompts treat craft advice as optional and give your brief priority. The editable preview validates the selected format before you apply the scene as one undoable edit. The workstation keeps notes and uncommitted previews with each open screenplay during the current session.

For generated scenes, the workstation uses the screenplay's page width to target 1–4 wrapped lines per Action block, with a goal of 1–6 sentences. Each block describes one shot or continuous visual beat with concrete details and specific, active verbs. Dialogue should reflect the speaker's point of view and state of mind in the moment, with distinct vocabulary, rhythm, and tactics for each character. Parentheticals stay within two wrapped lines and are limited to brief delivery directions; physical behavior and longer directions go in Action. Action uses literal description and spaced hyphens (` - `), and character ages appear in Action.

| Model | Focus | Quantization | Download | Context |
| --- | --- | --- | ---: | ---: |
| [Little LLM of Horror 14.6B](https://huggingface.co/DavidAU/Llama3-Little-LLM-Of-Horror_N_Fiction-14.6B-GGUF?not-for-all-audiences=true) | Slow-building horror and dark humor | Q4_K_M | 8.83 GB | 8,192 tokens |
| [Aesir 3B](https://huggingface.co/Novaciano/Llama-3.2-3b-NSFW_Aesir_Uncensored-GGUF) | Adult fiction and in-character roleplay | IQ4_XS | 2.04 GB | 4,096 tokens |
| [Huihui Qwen3.5 Opus 4B](https://huggingface.co/mradermacher/Huihui-Qwen3.5-4B-Claude-4.6-Opus-abliterated-GGUF) | Compact reasoning model for scene outlines and revisions | Q4_K_M | 2.71 GB | 8,192 tokens |

The picker groups models under **General creative writing** and **Adult fiction** and shows each model’s writing focus and download size. It lists models estimated to fit within total physical RAM, allowing room for inference buffers, the operating system, and the editor. Writing model downloads are capped at 10 GB per preset. The workstation prefers a compatible cached model and otherwise selects the compatible preset with the smallest download. After the verified download, generation runs offline and screenplay text and notes stay on the device.

Studio’s Switcher crate provides timed-text parsing, document conversion, and PDF/image OCR. [Switcher](../switcher/README.md)

Studio’s Playback crates provide the MP4 and MKV container readers and H.264 decoding. [Playback codecs and containers](../playback/README.md)

Automate requires Rust 1.95 or newer, CMake, a C++ compiler, and libclang. Run `cargo test --locked -p scrupulous-automate` from the Studio workspace root. [Studio build requirements](../../README.md#get-started)
