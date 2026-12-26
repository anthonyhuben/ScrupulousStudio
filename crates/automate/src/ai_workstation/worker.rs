//! Run native inference in a separate process so the editor can cancel it.
use super::{
    LiveWriting, WritingTask,
    chat::ChatRequest,
    context::ComposePrompt,
    model::{self, GeneratedPasses, GeneratedText, GenerationUpdate, WritingModel},
};
use scrupulous_studio_engine::SceneDraftFormat;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

const FLAG: &str = "--scene-writing-worker";
pub(super) const MAX_PROMPT_BYTES: usize = 96 * 1024;
const MAX_CHAT_BYTES: usize = 512 * 1024;
// Account for JSON escaping of Scruple and the optional background sections.
const MAX_COMPOSE_BYTES: usize = 512 * 1024;

pub(super) enum Request {
    Compose {
        prompt: ComposePrompt,
        task: WritingTask,
        format: SceneDraftFormat,
    },
    Chat(ChatRequest),
    Fact(String),
}

#[derive(serde::Deserialize, serde::Serialize)]
enum Reply {
    Phase(super::reasoning::Phase),
    Progress(String),
    FirstPass(GeneratedText),
    Finished(Result<GeneratedText, String>),
}

fn write_reply(output: &mut impl Write, reply: &Reply) -> Result<(), String> {
    serde_json::to_writer(&mut *output, reply).map_err(|error| error.to_string())?;
    output.write_all(b"\n").map_err(|error| error.to_string())?;
    output.flush().map_err(|error| error.to_string())
}

pub fn run_if_requested() -> bool {
    let mut args = std::env::args_os().skip(1);
    if !args.next().is_some_and(|arg| arg == FLAG) {
        return false;
    }
    let mut output = io::stdout().lock();
    let result = (|| {
        let model = args
            .next()
            .and_then(|key| {
                WritingModel::ALL
                    .into_iter()
                    .chain([WritingModel::QuickQuery])
                    .find(|model| key == model.key())
            })
            .ok_or("Choose a supported writing model.")?;
        let dir = args
            .next()
            .ok_or("The model cache directory is required.")?;
        let mode = args.next();
        let mode = mode.as_deref().and_then(std::ffi::OsStr::to_str);
        let fact = model == WritingModel::QuickQuery;
        if fact != (mode == Some("--fact")) {
            return Err("The selected model does not support this request.".into());
        }
        let worker_args: Vec<_> = args.collect();
        if worker_args.iter().any(|arg| arg == "--fountain") {
            return Err("AI Workstation only supports Scruple.".into());
        }
        let format = SceneDraftFormat::Scruple;
        let second_pass = !fact
            && worker_args.iter().any(|arg| arg == "--second-pass")
            && mode != Some("--ideas");
        let file = model.file();
        if !file.is_cached(Path::new(&dir)) {
            return Err("Download the selected writing model in the workstation first.".into());
        }
        let structured = worker_args.iter().any(|arg| arg == "--context");
        let mut prompt = String::new();
        let limit = if fact {
            1024
        } else if mode == Some("--chat") {
            MAX_CHAT_BYTES
        } else if structured {
            MAX_COMPOSE_BYTES
        } else {
            MAX_PROMPT_BYTES
        };
        io::stdin()
            .take((limit + 1) as u64)
            .read_to_string(&mut prompt)
            .map_err(|error| error.to_string())?;
        if prompt.len() > limit {
            return Err("The writing prompt is too large.".into());
        }
        let request = if fact {
            Request::Fact(prompt)
        } else if mode == Some("--chat") {
            let mut request: ChatRequest = serde_json::from_str(&prompt)
                .map_err(|_| "Could not read the local chat request.")?;
            request.format = SceneDraftFormat::Scruple;
            Request::Chat(request)
        } else {
            let task = match mode {
                Some("--plan") => WritingTask::Plan,
                Some("--from-plan") => WritingTask::FromPlan,
                Some("--ideas") => WritingTask::Brainstorm,
                Some("--action") => WritingTask::PolishAction,
                Some("--dialogue") => WritingTask::PolishDialogue,
                Some("--revise") => WritingTask::Revise,
                _ => WritingTask::Draft,
            };
            let prompt = if structured {
                serde_json::from_str(&prompt).map_err(|_| "Could not read the writing context.")?
            } else {
                ComposePrompt {
                    required: prompt,
                    ..Default::default()
                }
            };
            Request::Compose {
                prompt,
                task,
                format,
            }
        };
        model::generate(
            model,
            &file.path(Path::new(&dir)),
            &request,
            second_pass,
            |update| {
                let reply = match update {
                    GenerationUpdate::Phase(phase) => Reply::Phase(phase),
                    GenerationUpdate::Text(text) => Reply::Progress(text.to_owned()),
                    GenerationUpdate::FirstPass(first) => Reply::FirstPass(first.clone()),
                };
                write_reply(&mut output, &reply)
            },
        )
    })();
    let _ = write_reply(&mut output, &Reply::Finished(result));
    true
}

pub(super) fn generate(
    cache_dir: &Path,
    model: WritingModel,
    request: Request,
    second_pass: bool,
    cancelled: &AtomicBool,
    publish: impl FnMut(LiveWriting),
) -> Result<GeneratedPasses, String> {
    match &request {
        Request::Compose { format, .. } if *format != SceneDraftFormat::Scruple => {
            return Err("AI Workstation only supports Scruple.".into());
        }
        Request::Chat(request) if request.format != SceneDraftFormat::Scruple => {
            return Err("AI Workstation only supports Scruple.".into());
        }
        _ => {}
    }
    let executable = std::env::current_exe()
        .map_err(|error| format!("Could not locate the local writing worker. {error}"))?;
    let mut command = Command::new(executable);
    command
        .arg(FLAG)
        .arg(model.key())
        .arg(cache_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let fact = matches!(request, Request::Fact(_));
    let prompt = match request {
        Request::Compose { prompt, task, .. } => {
            match task {
                WritingTask::Draft => {
                    command.arg("--draft");
                }
                WritingTask::PolishAction => {
                    command.arg("--action");
                }
                WritingTask::PolishDialogue => {
                    command.arg("--dialogue");
                }
                WritingTask::Revise => {
                    command.arg("--revise");
                }
                WritingTask::Brainstorm => {
                    command.arg("--ideas");
                }
                WritingTask::Plan => {
                    command.arg("--plan");
                }
                WritingTask::FromPlan => {
                    command.arg("--from-plan");
                }
            }
            command.args(["--scruple", "--context"]);
            let prompt = serde_json::to_string(&prompt)
                .map_err(|_| "Could not prepare the writing context.")?;
            if prompt.len() > MAX_COMPOSE_BYTES {
                return Err(
                    "The writing context is too large. Shorten the notes or reduce references."
                        .into(),
                );
            }
            prompt
        }
        Request::Fact(question) => {
            command.arg("--fact");
            question
        }
        Request::Chat(request) => {
            command.arg("--chat");
            let prompt = serde_json::to_string(&request)
                .map_err(|_| "Could not prepare the local chat request.")?;
            if prompt.len() > MAX_CHAT_BYTES {
                return Err("The conversation is too large. Try clearing the chat or shortening your message.".into());
            }
            prompt
        }
    };
    if second_pass {
        command.arg("--second-pass");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut worker = Worker(
        command
            .spawn()
            .map_err(|error| format!("Could not start the local writing worker. {error}"))?,
    );
    let mut input = worker
        .0
        .stdin
        .take()
        .ok_or("The worker has no request stream.")?;
    let output = worker
        .0
        .stdout
        .take()
        .ok_or("The worker has no response stream.")?;
    let (sender, result) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("scrupulous-scene-writing-io".into())
        .spawn(move || {
            let sent = input.write_all(prompt.as_bytes());
            drop(input);
            if let Err(error) = sent {
                let _ = sender.send(Reply::Finished(Err(format!(
                    "Could not send the local writing request. {error}"
                ))));
                return;
            }
            for line in BufReader::new(output).lines() {
                let reply = line.ok().and_then(|line| serde_json::from_str(&line).ok());
                let Some(reply) = reply else { break };
                let finished = matches!(reply, Reply::Finished(_));
                if sender.send(reply).is_err() || finished {
                    break;
                }
            }
        })
        .map_err(|error| format!("Could not connect to the local writing worker. {error}"))?;

    let timeout = Duration::from_secs(if fact { 60 } else { 600 });
    collect_passes(&result, cancelled, timeout, publish)
}

fn collect_passes(
    replies: &mpsc::Receiver<Reply>,
    cancelled: &AtomicBool,
    timeout: Duration,
    mut publish: impl FnMut(LiveWriting),
) -> Result<GeneratedPasses, String> {
    let mut start = Instant::now();
    let mut first = None;
    let mut active_phase = None;
    let finished = loop {
        if cancelled.load(Ordering::Relaxed) {
            break Err("Generation cancelled.".into());
        }
        if start.elapsed() >= timeout {
            break Err(
                "The writing model timed out. Try a smaller model or shorten the context.".into(),
            );
        }
        match replies.recv_timeout(Duration::from_millis(50)) {
            Ok(Reply::Phase(phase)) => {
                active_phase = Some(phase);
                start = Instant::now();
                publish(LiveWriting {
                    phase: Some(phase),
                    second: first.is_some(),
                    ..Default::default()
                });
            }
            Ok(Reply::Progress(text)) => publish(LiveWriting {
                phase: active_phase,
                text,
                second: first.is_some(),
            }),
            Ok(Reply::FirstPass(result)) => {
                active_phase = None;
                first = Some(result);
                start = Instant::now();
                publish(LiveWriting {
                    second: true,
                    ..Default::default()
                });
            }
            Ok(Reply::Finished(result)) => break result,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                break Err("The model worker stopped before returning a response.".into());
            }
        }
    };
    match first {
        Some(first) => Ok(GeneratedPasses {
            first,
            second: Some(finished),
        }),
        None => finished.map(|first| GeneratedPasses {
            first,
            second: None,
        }),
    }
}

struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn live_updates_arrive_before_each_finished_pass() {
        let (sender, replies) = mpsc::channel();
        let cancelled = AtomicBool::new(false);
        let first = GeneratedText {
            text: "Mara takes the keys.".into(),
            reached_limit: false,
        };
        let second = GeneratedText {
            text: "Mara palms the keys before the guard turns.".into(),
            reached_limit: false,
        };
        sender.send(Reply::Progress("Mara takes".into())).unwrap();
        let mut seen = Vec::new();
        let passes = collect_passes(&replies, &cancelled, Duration::from_secs(1), |update| {
            if !update.second {
                sender.send(Reply::FirstPass(first.clone())).unwrap();
                sender.send(Reply::Progress("Mara palms".into())).unwrap();
            }
            if update.second && !update.text.is_empty() {
                sender.send(Reply::Finished(Ok(second.clone()))).unwrap();
            }
            seen.push((update.second, update.text));
        })
        .unwrap();

        assert_eq!(
            seen,
            [
                (false, "Mara takes".into()),
                (true, String::new()),
                (true, "Mara palms".into())
            ]
        );
        assert_eq!(passes.first.text, first.text);
        assert_eq!(passes.second.unwrap().unwrap().text, second.text);
    }

    #[test]
    fn cancelling_during_critique_keeps_the_first_draft_and_no_private_text() {
        use super::super::reasoning::Phase;
        let (sender, replies) = mpsc::channel();
        let cancelled = AtomicBool::new(false);
        for phase in [
            Phase::Thinking,
            Phase::Analyzing,
            Phase::Planning,
            Phase::Writing,
        ] {
            sender.send(Reply::Phase(phase)).unwrap();
        }
        sender
            .send(Reply::FirstPass(GeneratedText {
                text: "First draft".into(),
                reached_limit: false,
            }))
            .unwrap();
        sender.send(Reply::Phase(Phase::Critiquing)).unwrap();
        let mut phases = Vec::new();
        let passes = collect_passes(&replies, &cancelled, Duration::from_secs(1), |live| {
            assert!(live.text.is_empty());
            if let Some(phase) = live.phase {
                phases.push(phase);
                if phase == Phase::Critiquing {
                    assert!(live.second);
                    cancelled.store(true, Ordering::Relaxed);
                }
            }
        })
        .unwrap();
        assert_eq!(
            phases,
            [
                Phase::Thinking,
                Phase::Analyzing,
                Phase::Planning,
                Phase::Writing,
                Phase::Critiquing
            ]
        );
        let (review, error) = passes.for_review(true).unwrap();
        assert_eq!(review.first.text, "First draft");
        assert!(review.second.is_none() && error.is_none());
    }

    #[test]
    fn cancelling_during_refinement_keeps_the_completed_first_pass() {
        let (sender, replies) = mpsc::channel();
        let cancelled = AtomicBool::new(false);
        sender
            .send(Reply::FirstPass(GeneratedText {
                text: "First draft".into(),
                reached_limit: false,
            }))
            .unwrap();
        let passes = collect_passes(&replies, &cancelled, Duration::from_secs(1), |update| {
            assert!(update.second);
            cancelled.store(true, Ordering::Relaxed);
        })
        .unwrap();
        let (review, error) = passes.for_review(true).unwrap();
        assert_eq!(review.first.text, "First draft");
        assert!(review.second.is_none());
        assert!(error.is_none());
    }
}
