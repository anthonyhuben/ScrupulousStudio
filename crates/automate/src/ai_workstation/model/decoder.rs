//! Token decoding shared by private preparation stages and visible passes.
use super::{
    BATCH_SIZE, GeneratedText, GenerationUpdate, Request, WritingModel, WritingTask, response_text,
    stream_reply,
};
use llama_cpp_2::{
    context::LlamaContext, llama_batch::LlamaBatch, model::LlamaModel, sampling::LlamaSampler,
    token::LlamaToken,
};
use std::time::{Duration, Instant};

pub(super) struct NativeThinking {
    pub open: Vec<LlamaToken>,
    close: Vec<LlamaToken>,
    stop: LlamaToken,
    budget: usize,
}

impl NativeThinking {
    pub fn detect(model: WritingModel, weights: &LlamaModel, budget: usize) -> Option<Self> {
        if budget == 0 || model == WritingModel::QuickQuery {
            return None;
        }
        let template = weights.chat_template(None).ok()?;
        let template = template.to_str().ok()?;
        let vocab = weights.vocab();
        let stop = Self::stop_token(
            template,
            &vocab.tokenize(b"<think>", false, true),
            &vocab.tokenize(b"</think>", false, true),
        )?;
        Some(Self {
            open: vocab.tokenize(b"<|im_end|>\n<|im_start|>assistant\n<think>\n", false, true),
            close: vocab.tokenize(b"\n</think>\n\n", false, true),
            stop,
            budget,
        })
    }

    fn stop_token(template: &str, open: &[LlamaToken], close: &[LlamaToken]) -> Option<LlamaToken> {
        let ([start], [stop]) = (open, close) else {
            return None;
        };
        (start != stop && template.contains("<think>") && template.contains("</think>"))
            .then_some(*stop)
    }

    pub fn fit(&self, available: usize) -> usize {
        self.budget
            .min(available.saturating_sub(self.open.len() + self.close.len()))
    }
}

pub(super) struct Decoder<'a, 'm> {
    weights: &'m LlamaModel,
    context: LlamaContext<'a>,
    batch: LlamaBatch<'static>,
    pub position: usize,
}

impl<'a, 'm> Decoder<'a, 'm> {
    pub fn new(context: LlamaContext<'a>, weights: &'m LlamaModel) -> Self {
        Self {
            weights,
            context,
            batch: LlamaBatch::new(BATCH_SIZE, 1),
            position: 0,
        }
    }

    pub fn reset(&mut self) {
        self.context.clear_kv_cache();
        self.position = 0;
    }

    fn sample(&self, sampler: &mut LlamaSampler) -> LlamaToken {
        sampler.sample(&self.context, -1)
    }

    pub fn decode(&mut self, tokens: &[LlamaToken]) -> Result<(), String> {
        let end = self.position + tokens.len();
        if end > self.context.n_ctx() as usize {
            return Err("The writing model’s context window is full.".into());
        }
        for chunk in tokens.chunks(BATCH_SIZE) {
            self.batch.clear();
            for &token in chunk {
                self.batch
                    .add(token, self.position as i32, &[0], self.position + 1 == end)
                    .map_err(|error| error.to_string())?;
                self.position += 1;
            }
            self.context
                .decode(&mut self.batch)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    // Native tokens only enter this stage's model state. Never detokenize
    // them or pass them to the progress channel or the structured sampler.
    pub fn think(&mut self, native: &NativeThinking, limit: usize) -> Result<(), String> {
        let weights = self.weights;
        let mut sampler = LlamaSampler::chain_simple([
            LlamaSampler::penalties(weights.n_vocab(), 96, 1.06, 0.0, 0.0),
            LlamaSampler::top_k(20),
            LlamaSampler::top_p(0.95, 1),
            LlamaSampler::temp(0.7),
            LlamaSampler::dist(u32::MAX),
        ]);
        for _ in 0..limit {
            let token = self.sample(&mut sampler);
            if token == native.stop || weights.vocab().is_eog(token) {
                break;
            }
            self.decode(&[token])?;
        }
        // Also close on budget exhaustion. Start the grammar after the
        // delimiter, with the full structured answer budget still available.
        self.decode(&native.close)
    }

    pub fn generate(
        &mut self,
        request: &Request,
        rules: Option<(&str, &str)>,
        temperature: f32,
        limit: usize,
        visible: bool,
        on_update: &mut impl FnMut(GenerationUpdate<'_>) -> Result<(), String>,
    ) -> Result<GeneratedText, String> {
        let weights = self.weights;
        let vocab = weights.vocab();
        let compose = matches!(request, Request::Compose { .. });
        let grammar = rules
            .map(|(rules, root)| LlamaSampler::grammar(weights, rules, root))
            .transpose()
            .map_err(|error| format!("Could not constrain the model response. {error}"))?;
        let mut sampler = if matches!(request, Request::Fact(_)) {
            LlamaSampler::chain_simple(grammar.into_iter().chain([LlamaSampler::greedy()]))
        } else {
            // Discourage repeated phrases within prose. Reset at record and
            // field boundaries so Scruple syntax and recurring cues stay cheap.
            let dry = matches!(
                request,
                Request::Compose {
                    task: WritingTask::Draft | WritingTask::FromPlan,
                    ..
                }
            )
            .then(|| LlamaSampler::dry(weights, 1.1, 1.8, 4, 768, ["\n", "\":\""]));
            LlamaSampler::chain_simple(grammar.into_iter().chain(dry).chain([
                LlamaSampler::penalties(weights.n_vocab(), 96, 1.05, 0.0, 0.0),
                LlamaSampler::top_k(40),
                LlamaSampler::top_p(0.95, 1),
                LlamaSampler::min_p(0.05, 1),
                LlamaSampler::temp(temperature),
                LlamaSampler::dist(u32::MAX), // llama.cpp's random seed sentinel
            ]))
        };
        let mut output = Vec::new();
        let mut reached_limit = true;
        let mut last_update: Option<Instant> = None;
        for _ in 0..limit {
            let token = self.sample(&mut sampler);
            if vocab.is_eog(token) {
                reached_limit = false;
                break;
            }
            vocab.token_to_piece_into(token, &mut output, false, None);
            if visible
                && stream_reply(request)
                && last_update.is_none_or(|time| time.elapsed() >= Duration::from_millis(50))
            {
                let bytes = match std::str::from_utf8(&output) {
                    Err(error) if error.error_len().is_none() => &output[..error.valid_up_to()],
                    _ => &output,
                };
                let text = String::from_utf8_lossy(bytes);
                let text = response_text(&text, compose);
                if !text.is_empty() {
                    on_update(GenerationUpdate::Text(text))?;
                    last_update = Some(Instant::now());
                }
            }
            self.decode(&[token])?;
        }
        let text = String::from_utf8_lossy(&output);
        let text = response_text(&text, compose);
        if text.is_empty() && visible {
            return Err("The model returned an empty response. Try again.".into());
        }
        Ok(GeneratedText {
            text: text.into(),
            reached_limit,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_thinking_requires_distinct_atomic_markers_and_a_matching_template() {
        let open = [LlamaToken(1)];
        let close = [LlamaToken(2)];
        let template = "assistant\n<think>\n</think>";
        assert_eq!(
            NativeThinking::stop_token(template, &open, &close),
            Some(close[0])
        );
        assert!(NativeThinking::stop_token("assistant", &open, &close).is_none());
        assert!(NativeThinking::stop_token(template, &open, &open).is_none());
        assert!(
            NativeThinking::stop_token(template, &open, &[LlamaToken(2), LlamaToken(3)]).is_none()
        );
    }

    #[test]
    fn thinking_budget_reserves_opening_and_forced_close() {
        let native = NativeThinking {
            open: vec![LlamaToken(1); 8],
            close: vec![LlamaToken(2); 3],
            stop: LlamaToken(2),
            budget: 128,
        };
        assert_eq!(native.fit(10), 0);
        assert_eq!(native.fit(11), 0);
        assert_eq!(native.fit(19), 8);
        assert_eq!(native.fit(4096), 128);
    }
}
