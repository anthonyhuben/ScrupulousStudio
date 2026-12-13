use super::{Message, ModelVariant, Progress, worker::Reply};
use crate::model_download::{self, ModelFile};
use llama_cpp_2::{
    LogOptions,
    context::{LlamaContext, params::LlamaContextParams},
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{LlamaModel, params::LlamaModelParams},
    mtmd::{MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText, mtmd_default_marker},
    sampling::LlamaSampler,
    send_logs_to_tracing,
};
use std::{
    fs,
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
};
use unicode_segmentation::UnicodeSegmentation;

const SMALL_WEIGHTS: ModelFile = ModelFile {
    name: "Gliese-Qwen3.5-0.8B-Abliterated-Caption.i1-Q6_K.gguf",
    url: "https://huggingface.co/mradermacher/Gliese-Qwen3.5-0.8B-Abliterated-Caption-i1-GGUF/resolve/15a252ac2ae6e006a694b3b032715e09ebe49ec1/Gliese-Qwen3.5-0.8B-Abliterated-Caption.i1-Q6_K.gguf?download=true",
    bytes: 629_749_600,
    sha256: "f058b30fc8967ac4e7a225ff561bfa295f41aae42c758f1cf08ef39175c7d379",
};
const SMALL_PROJECTOR: ModelFile = ModelFile {
    name: "Gliese-Qwen3.5-0.8B-Abliterated-Caption.mmproj-f16.gguf",
    url: "https://huggingface.co/prithivMLmods/Gliese-Qwen3.5-0.8B-Abliterated-Caption/resolve/c7ff2f8b3001e96eaf1d1a03f316953381f8e625/GGUF/Gliese-Qwen3.5-0.8B-Abliterated-Caption.mmproj-f16.gguf?download=true",
    bytes: 207_346_048,
    sha256: "ea3d4c123049d35e36d73f71ac15d0e97cad23bcd440931f222e3acf712f1d77",
};
const MEDIUM_WEIGHTS: ModelFile = ModelFile {
    name: "Gliese-Qwen3.5-2B-Abliterated-Caption.i1-Q4_K_M.gguf",
    url: "https://huggingface.co/mradermacher/Gliese-Qwen3.5-2B-Abliterated-Caption-i1-GGUF/resolve/df98c0596dd92f7c9c44c4cd6dfc669e30c116c4/Gliese-Qwen3.5-2B-Abliterated-Caption.i1-Q4_K_M.gguf?download=true",
    bytes: 1_270_814_016,
    sha256: "bc4035ffd47a310f8ee8ebdb7d05a2e3b2d486b5be891a8b82d918c791ac00bd",
};
const MEDIUM_PROJECTOR: ModelFile = ModelFile {
    name: "Gliese-Qwen3.5-2B-Abliterated-Caption.mmproj-Q8_0.gguf",
    url: "https://huggingface.co/mradermacher/Gliese-Qwen3.5-2B-Abliterated-Caption-GGUF/resolve/527e9ed826792bcd39cc88e3a4315ea1d1ffde64/Gliese-Qwen3.5-2B-Abliterated-Caption.mmproj-Q8_0.gguf?download=true",
    bytes: 364_664_608,
    sha256: "a57ff224f8e0171e75ee8122e0eec4a92c01d0d83dd021df48e82547403483ca",
};
const LARGE_WEIGHTS: ModelFile = ModelFile {
    name: "Gliese-Qwen3.5-4B-Abliterated-Caption.i1-IQ2_XS.gguf",
    url: "https://huggingface.co/mradermacher/Gliese-Qwen3.5-4B-Abliterated-Caption-i1-GGUF/resolve/32b453312dd99c4915741384a936e7e3597ddc73/Gliese-Qwen3.5-4B-Abliterated-Caption.i1-IQ2_XS.gguf?download=true",
    bytes: 1_492_973_792,
    sha256: "63be8d6a26afc8795b065ee8a7ced7be95be1290e09a92344f277a51e0c30d97",
};
const LARGE_PROJECTOR: ModelFile = ModelFile {
    name: "Gliese-Qwen3.5-4B-Abliterated-Caption.mmproj-Q8_0.gguf",
    url: "https://huggingface.co/mradermacher/Gliese-Qwen3.5-4B-Abliterated-Caption-GGUF/resolve/e1c502f13a722ba56d45241ad3ad49e67aff8187/Gliese-Qwen3.5-4B-Abliterated-Caption.mmproj-Q8_0.gguf?download=true",
    bytes: 366_894_880,
    sha256: "e91cc038c7825448ddd2e5678f7e3af2b324c22284cb37b7a5cc06f5e0a36661",
};
const GEMMA3_Q3_WEIGHTS: ModelFile = ModelFile {
    name: "gemma-3-4b-it-null-space-abliterated-q3_k_s.gguf",
    url: "https://huggingface.co/jwest33/gemma-3-4b-it-null-space-abliterated-GGUF/resolve/a2ab8c9e6aecb434193497e2f209d1d612f4d032/gemma-3-4b-it-null-space-abliterated-q3_k_s.gguf?download=true",
    bytes: 1_937_364_288,
    sha256: "2948ae691ae5b770acaee9170450eb266c35241a3031105aad5a19746bf7c9fd",
};
const GEMMA3_PROJECTOR: ModelFile = ModelFile {
    name: "gemma-3-4b-it-mmproj-mmproj-F16.gguf",
    url: "https://huggingface.co/jwest33/gemma-3-4b-it-null-space-abliterated-GGUF/resolve/a2ab8c9e6aecb434193497e2f209d1d612f4d032/gemma-3-4b-it-mmproj-mmproj-F16.gguf?download=true",
    bytes: 851_251_328,
    sha256: "731199e016ec5f227b8293fef839899472e0ee4c51adf5f9e5cb66f6558fa142",
};
const CONTEXT_TOKENS: u32 = 2048;
const BATCH_TOKENS: i32 = 128;
const MAX_ACTION_CHARS: usize = 240;
const MAX_ACTION_STRINGS: usize = 4;
const MAX_ACTION_TOKENS: i32 = 256;
const FRAME_EDGE: u32 = 768;

const ACTION_PROMPT: &str = "Write the action description for a screenplay scene that matches this image. \
    Describe only what a camera would capture, in present tense.\n\n\
    Start with the person, object, or action that draws the eye first. Then describe the \
    foreground, midground, and background. Choose 2 to 4 visible details that suggest character, \
    mood, or story. Leave out plain walls, generic furniture, and repeating patterns.\n\n\
    Introduce each person with an apparent age range (such as 30s, elderly, or child), one or two \
    visible physical details, and what they are doing. Mention clothing only when it reveals \
    character or matters to the plot.\n\n\
    STYLE\n\
    - Present tense, active voice.\n\
    - Concrete nouns, strong verbs, and at most one adjective per noun.\n\
    - Keep each sentence under 12 words. Keep sentences short and use fragments on purpose.\n\
    - Match pace to content: fast action gets short sentences; quiet moments get slightly longer ones.\n\
    - Show emotion through expression, posture, and gesture.\n\
    - Every sentence must contain something visible.\n\n\
    AVOID\n\
    Camera terms, dialogue, thoughts, symbolism, and phrases such as \"we see,\" \"there is,\" \
    \"appears to be,\" \"seems to,\" or \"it looks like.\" Avoid abstract or judgmental words \
    such as mysterious, beautiful, eerie, peaceful, or creepy. Describe the visible detail that \
    creates the feeling. If an object is unclear, call it \"a dark object.\"\n\n\
    OUTPUT\n\
    Return only a JSON array of 2 to 4 strings, one sentence or fragment per string.\n\n\
    Example: [\"A MAN in his 70s grips the table, cardigan cuffs frayed.\", \
    \"Across from him, an empty chair.\", \"A low candle burns between them.\", \
    \"Rain streaks the window glass.\"]";

pub(super) fn serve(
    cache_dir: &Path,
    variant: ModelVariant,
    cpu_only: bool,
    frames: impl IntoIterator<Item = PathBuf>,
    mut reply: impl FnMut(Reply) -> Result<(), String>,
) -> Result<(), String> {
    let [weights, projector] = files(variant);
    send_logs_to_tracing(LogOptions::default());
    let backend = LlamaBackend::init()
        .map_err(|error| format!("Could not initialize on-device vision. {error}"))?;
    let gpu = !cpu_only && backend.supports_gpu_offload();
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get().min(6) as i32);
    let params = if gpu {
        LlamaModelParams::default().with_n_gpu_layers(u32::MAX)
    } else {
        LlamaModelParams::default()
            .with_n_gpu_layers(0)
            .with_devices(&[])
            .map_err(|error| error.to_string())?
    };
    let model = LlamaModel::load_from_file(&backend, cache_dir.join(weights.name), &params)
        .map_err(|error| format!("Could not load the vision model. {error}"))?;
    let context_params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(CONTEXT_TOKENS))
        .with_n_batch(BATCH_TOKENS as u32)
        .with_n_ubatch(BATCH_TOKENS as u32)
        .with_n_threads(threads)
        .with_n_threads_batch(threads);
    let mut context = model
        .new_context(&backend, context_params)
        .map_err(|error| format!("Could not start on-device vision. {error}"))?;
    let projector_params = MtmdContextParams {
        n_threads: threads,
        use_gpu: gpu,
        print_timings: false,
        image_max_tokens: 384,
        ..Default::default()
    };
    let projector_path = cache_dir.join(projector.name);
    let mut vision = MtmdContext::init_from_file(
        projector_path
            .to_str()
            .ok_or("The vision model folder must have a UTF-8 path.")?,
        &model,
        &projector_params,
    )
    .map_err(|error| format!("Could not load the vision projector. {error}"))?;
    reply(Reply::Ready { gpu })?;
    for frame in frames {
        reply(Reply::Frame(describe_frame(
            &model,
            &mut vision,
            &mut context,
            &frame,
            variant,
        )))?;
    }
    Ok(())
}

pub(super) fn prepare_model(
    cache_dir: &Path,
    variant: ModelVariant,
    cancelled: &AtomicBool,
    notify: &(impl Fn(Message) + Sync),
) -> Result<(), String> {
    let model_files = files(variant);
    let missing: Vec<_> = model_files
        .iter()
        .copied()
        .filter(|file| !file.is_cached(cache_dir))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(cache_dir)
        .map_err(|error| format!("Could not create the model cache. {error}"))?;
    let total_bytes = total_bytes(variant);
    let downloaded = total_bytes - missing.iter().map(|file| file.bytes).sum::<u64>();
    notify(Message::Progress(Progress::Downloading(downloaded)));
    let agent = model_download::agent();
    let file_progress: Vec<_> = missing.iter().map(|_| AtomicU64::new(0)).collect();
    let reported_progress = AtomicU64::new(downloaded);
    let results = thread::scope(|scope| {
        let handles: Vec<_> = missing
            .into_iter()
            .enumerate()
            .map(|(index, file)| {
                let agent = agent.clone();
                let file_progress = &file_progress;
                let reported_progress = &reported_progress;
                scope.spawn(move || {
                    file.download(cache_dir, &agent, cancelled, &|bytes| {
                        file_progress[index].store(bytes, Ordering::Relaxed);
                        let current = file_progress
                            .iter()
                            .map(|progress| progress.load(Ordering::Relaxed))
                            .sum::<u64>()
                            + downloaded;
                        let current = reported_progress
                            .fetch_max(current, Ordering::Relaxed)
                            .max(current);
                        notify(Message::Progress(Progress::Downloading(current)));
                    })
                    .map_err(|error| error.to_string())
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join())
            .collect::<Vec<_>>()
    });
    for result in results {
        match result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                if cancelled.load(Ordering::Relaxed) {
                    return Ok(());
                }
                return Err(format!("Could not download the vision model. {error}"));
            }
            Err(_) => return Err("A vision model download worker stopped unexpectedly.".into()),
        }
    }
    Ok(())
}

pub(super) fn is_downloaded(cache_dir: &Path, variant: ModelVariant) -> bool {
    files(variant).iter().all(|file| file.is_cached(cache_dir))
}

pub(super) fn total_bytes(variant: ModelVariant) -> u64 {
    files(variant).iter().map(|file| file.bytes).sum()
}

fn files(variant: ModelVariant) -> [ModelFile; 2] {
    match variant {
        ModelVariant::Small => [SMALL_WEIGHTS, SMALL_PROJECTOR],
        ModelVariant::Medium => [MEDIUM_WEIGHTS, MEDIUM_PROJECTOR],
        ModelVariant::Large => [LARGE_WEIGHTS, LARGE_PROJECTOR],
        ModelVariant::Gemma3Q3 => [GEMMA3_Q3_WEIGHTS, GEMMA3_PROJECTOR],
    }
}

fn describe_frame(
    model: &LlamaModel,
    vision: &mut MtmdContext,
    context: &mut LlamaContext<'_>,
    frame: &Path,
    variant: ModelVariant,
) -> Result<String, String> {
    let image = crate::subtitle_video::open_review_still(frame)
        .map_err(|error| format!("Could not read the frame. {error}"))?;
    let image = if image.width().max(image.height()) > FRAME_EDGE {
        image.resize(
            FRAME_EDGE,
            FRAME_EDGE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        image
    }
    .into_rgb8();
    let bitmap = MtmdBitmap::from_image_data(image.width(), image.height(), image.as_raw())
        .map_err(|error| format!("Could not prepare the frame. {error}"))?;
    // Gemma 3 and Qwen3.5 use different turn formats; Qwen3.5 also needs
    // its empty thinking section prefixed before generation.
    let (user_start, user_end, assistant_start, assistant_suffix) = match variant {
        ModelVariant::Gemma3Q3 => (
            "<start_of_turn>user\n",
            "<end_of_turn>\n",
            "<start_of_turn>model\n",
            "",
        ),
        _ => (
            "<|im_start|>user\n",
            "<|im_end|>\n",
            "<|im_start|>assistant\n",
            "<think>\n\n</think>\n\n",
        ),
    };
    let text = MtmdInputText {
        text: format!(
            "{user_start}{}\n{ACTION_PROMPT} The complete Action block must stay within \
            {MAX_ACTION_CHARS} characters, including spaces and punctuation.{user_end}\
            {assistant_start}{assistant_suffix}",
            mtmd_default_marker()
        ),
        add_special: true,
        parse_special: true,
    };
    let chunks = vision
        .tokenize(text, &[&bitmap])
        .map_err(|error| error.to_string())?;
    if chunks.total_tokens() + MAX_ACTION_TOKENS as usize > context.n_ctx() as usize {
        return Err("The frame exceeds the vision model's context size.".into());
    }
    context.clear_kv_cache();
    let position = chunks
        .eval_chunks(vision, context, 0, 0, BATCH_TOKENS, true)
        .map_err(|error| format!("Could not analyze the frame. {error}"))?;
    let grammar = format!(
        r#"
root ::= "[" ws sentence (ws "," ws sentence){{1,{}}} ws "]"
sentence ::= "\"" char+ "\""
char ::= [^"\\\x00-\x1f] | "\\" ["\\/]
ws ::= " "?
"#,
        MAX_ACTION_STRINGS - 1
    );
    let grammar =
        LlamaSampler::grammar(model, &grammar, "root").map_err(|error| error.to_string())?;
    let mut sampler = LlamaSampler::chain_simple([grammar, LlamaSampler::greedy()]);
    let vocab = model.vocab();
    let mut batch = LlamaBatch::new(1, 1);
    let mut output = Vec::new();
    for position in position..position + MAX_ACTION_TOKENS {
        let token = sampler.sample(context, -1);
        if vocab.is_eog(token) {
            break;
        }
        vocab.token_to_piece_into(token, &mut output, false, None);
        batch.clear();
        batch
            .add(token, position, &[0], true)
            .map_err(|error| error.to_string())?;
        context
            .decode(&mut batch)
            .map_err(|error| error.to_string())?;
    }
    parse_action(&output)
}

fn parse_action(output: &[u8]) -> Result<String, String> {
    let parts = decode_action_strings(output)?;
    let mut action = Vec::new();
    let mut action_chars = 0;
    for sentence in parts.iter().flat_map(|part| part.unicode_sentences()) {
        let mut sentence = sentence.split_whitespace().collect::<Vec<_>>().join(" ");
        let visible_len = trim_action_commentary(&sentence).len();
        sentence.truncate(visible_len);
        if sentence.is_empty() {
            continue;
        }
        let lower = sentence.to_lowercase();
        if ["cut to ", "fade in", "fade out", "dissolve to "]
            .iter()
            .any(|phrase| lower.starts_with(phrase))
            || [
                "the camera pans",
                "the camera tilts",
                "the camera zooms",
                "the camera tracks",
                "the camera follows",
                "the camera cuts",
                "the camera focuses",
                "close-up",
                "close up of",
                "wide shot",
                "the shot shows",
                "the image shows",
                "in this image",
                "in this frame",
                "visible in the frame",
            ]
            .iter()
            .any(|phrase| lower.contains(phrase))
        {
            continue;
        }
        if !sentence
            .trim_end_matches(['"', '\'', '’', '”', ')'])
            .ends_with(['.', '!', '?', '…'])
        {
            sentence.push('.');
        }
        if action.contains(&sentence) {
            continue;
        }
        let added_chars = sentence.chars().count() + usize::from(!action.is_empty());
        if action_chars + added_chars > MAX_ACTION_CHARS {
            if action.is_empty() {
                return Ok(fit_long_action_sentence(&sentence));
            }
            break;
        }
        action_chars += added_chars;
        action.push(sentence);
        if action.len() == MAX_ACTION_STRINGS {
            break;
        }
    }
    if action.is_empty() {
        return Err("The model returned no usable Action text.".into());
    }
    Ok(action.join(" "))
}

fn trim_action_commentary(sentence: &str) -> &str {
    let mut visible = sentence;
    while let Some((before, clause)) = visible.rsplit_once([',', ';', '—', '–']) {
        let inside_quote = before
            .chars()
            .filter(|ch| matches!(ch, '"' | '“' | '”'))
            .count()
            % 2
            != 0;
        if inside_quote || !is_action_commentary(clause) {
            break;
        }
        visible = before.trim_end();
    }
    if is_action_commentary(visible) {
        ""
    } else {
        visible
    }
}

fn is_action_commentary(clause: &str) -> bool {
    let lower = clause.trim_start().to_ascii_lowercase();
    let clause = lower.strip_prefix("and ").unwrap_or(&lower);
    [
        "adding a personal touch",
        "adding to the atmosphere",
        "adding to the mood",
        "creating a sense of",
        "emphasizing the subject",
        "emphasizing the subjects",
        "emphasising the subject",
        "emphasising the subjects",
        "framing the scene",
        "hinting at a moment",
        "inviting the viewer",
        "setting the mood",
        "setting the tone",
        "the scene captures",
    ]
    .iter()
    .any(|phrase| {
        clause.strip_prefix(phrase).is_some_and(|rest| {
            rest.chars()
                .next()
                .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_')
        })
    })
}

fn decode_action_strings(output: &[u8]) -> Result<Vec<String>, &'static str> {
    const INVALID_DRAFT: &str = "The model did not finish a valid Action draft.";
    const THINK_END: &[u8] = b"</think>";
    let output = output.trim_ascii_start();
    let output = if let Some(thoughts) = output.strip_prefix(b"<think>") {
        let end = thoughts
            .windows(THINK_END.len())
            .position(|window| window == THINK_END)
            .ok_or(INVALID_DRAFT)?;
        thoughts[end + THINK_END.len()..].trim_ascii_start()
    } else {
        output
    };

    match serde_json::from_slice(output) {
        Ok(parts) => return Ok(parts),
        Err(error) if !error.is_eof() => return Err(INVALID_DRAFT),
        Err(_) => {}
    }

    // A generation can reach its token limit inside an otherwise valid JSON array.
    let mut rest = output.strip_prefix(b"[").ok_or(INVALID_DRAFT)?;
    let mut parts = Vec::new();
    loop {
        let mut strings = serde_json::Deserializer::from_slice(rest).into_iter::<String>();
        match strings.next() {
            Some(Ok(part)) => parts.push(part),
            Some(Err(error)) if !error.is_eof() => return Err(INVALID_DRAFT),
            _ => break,
        }
        let Some(next) = rest[strings.byte_offset()..]
            .trim_ascii_start()
            .strip_prefix(b",")
        else {
            break;
        };
        rest = next;
    }
    if parts.is_empty() {
        return Err(INVALID_DRAFT);
    }
    Ok(parts)
}

fn fit_long_action_sentence(sentence: &str) -> String {
    let Some((limit, _)) = sentence.char_indices().nth(MAX_ACTION_CHARS) else {
        return sentence.to_owned();
    };
    let word_end = sentence
        .split_word_bound_indices()
        .map(|(start, word)| start + word.len())
        .take_while(|&end| end <= limit)
        .last()
        .unwrap_or(limit);
    sentence[..word_end].trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_cache_requires_both_complete_files() -> std::io::Result<()> {
        let cache = tempfile::tempdir()?;
        let path = cache.path();
        assert!(!is_downloaded(path, ModelVariant::Small));

        fs::File::create(path.join(SMALL_WEIGHTS.name))?.set_len(SMALL_WEIGHTS.bytes)?;
        assert!(!is_downloaded(path, ModelVariant::Small));

        let projector = fs::File::create(path.join(SMALL_PROJECTOR.name))?;
        projector.set_len(SMALL_PROJECTOR.bytes - 1)?;
        assert!(!is_downloaded(path, ModelVariant::Small));

        projector.set_len(SMALL_PROJECTOR.bytes)?;
        assert!(is_downloaded(path, ModelVariant::Small));
        Ok(())
    }

    #[test]
    fn action_draft_allows_varied_sentence_structure_and_omits_camera_directions() {
        let result = parse_action(br#"["The camera pans left. Wet pavement. A red boot skids.", "A man grabs the rail.", "The door swings shut."]"#);
        assert_eq!(
            result.as_deref(),
            Ok("Wet pavement. A red boot skids. A man grabs the rail. The door swings shut.")
        );
        assert_eq!(
            parse_action(br#"["Two silver rings"]"#).as_deref(),
            Ok("Two silver rings.")
        );
        assert_eq!(
            parse_action(br#"["She stumbles, gripping the rail. His jacket is cut to ribbons."]"#)
                .as_deref(),
            Ok("She stumbles, gripping the rail. His jacket is cut to ribbons.")
        );
        assert_eq!(
            parse_action(br#"["She grips the rail. She grips the rail."]"#).as_deref(),
            Ok("She grips the rail.")
        );
        assert!(parse_action(br#"["Close-up of a ring."]"#).is_err());
        assert!(parse_action(br#"["An unfinished line"#).is_err());
    }

    #[test]
    fn action_draft_removes_commentary_and_keeps_the_visible_details() {
        let output = br#"["She wears a red pin, adding a personal touch to her appearance.", "Light rims two figures, emphasizing the subjects.", "The scene captures a moment of triumph."]"#;
        assert_eq!(
            parse_action(output).as_deref(),
            Ok("She wears a red pin. Light rims two figures.")
        );
    }

    #[test]
    fn action_draft_keeps_visible_gestures_and_quoted_text() {
        let output = br#"["She stumbles, gripping the rail.", "He stirs, adding a touch of salt.", "A card reads \"Clothes, adding a personal touch\"."]"#;
        assert_eq!(
            parse_action(output).as_deref(),
            Ok(
                "She stumbles, gripping the rail. He stirs, adding a touch of salt. A card reads \"Clothes, adding a personal touch\"."
            )
        );
    }

    #[test]
    fn action_draft_caps_the_entire_block_at_240_characters() -> serde_json::Result<()> {
        let block = format!("{} wet boots.", "é".repeat(229));
        assert_eq!(block.chars().count(), 240);
        let output = serde_json::to_vec(&[block.as_str(), "The door swings shut."])?;
        assert_eq!(parse_action(&output).as_deref(), Ok(block.as_str()));

        let block = format!("{} wet boots.", "é".repeat(226));
        assert_eq!(format!("{block} Go.").chars().count(), 241);
        let output = serde_json::to_vec(&[block.as_str(), "Go."])?;
        assert_eq!(parse_action(&output).as_deref(), Ok(block.as_str()));

        let prefix = "é ".repeat(119);
        let long_sentence = format!("{prefix}runner.");
        let output = serde_json::to_vec(&[long_sentence])?;
        assert_eq!(parse_action(&output).as_deref(), Ok(prefix.trim_end()));
        Ok(())
    }

    #[test]
    fn action_draft_keeps_at_most_four_sentences() -> serde_json::Result<()> {
        let sentences = [
            "Rain falls.",
            "Glass cracks.",
            "Boots slip.",
            "She ducks.",
            "He turns.",
        ];
        let output = serde_json::to_vec(&sentences)?;
        let expected = sentences[..4].join(" ");
        assert_eq!(parse_action(&output).as_deref(), Ok(expected.as_str()));
        Ok(())
    }

    #[test]
    fn action_draft_recovers_complete_strings_from_a_truncated_array() {
        let output = br#"["A sign reads \"OPEN\".", "Rain streaks the glass.", "The door"#;
        assert_eq!(
            parse_action(output).as_deref(),
            Ok("A sign reads \"OPEN\". Rain streaks the glass.")
        );
        assert!(parse_action(br#"["Rain falls.", false"#).is_err());
    }

    #[test]
    fn action_draft_discards_leading_thoughts() {
        let output = br#"<think>Try ["An invented detail."] first.</think> ["Rain streaks the glass.", "The door shuts."]"#;
        assert_eq!(
            parse_action(output).as_deref(),
            Ok("Rain streaks the glass. The door shuts.")
        );
        assert!(parse_action(br#"<think>["An invented detail."]"#).is_err());
    }
}
