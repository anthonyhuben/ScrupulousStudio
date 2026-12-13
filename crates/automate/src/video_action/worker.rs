//! Isolate native inference so a stalled frame can be stopped and the batch can continue.
use super::{Message, ModelVariant, Progress, Target, model};
use std::{
    ffi::OsString,
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

const WORKER_FLAG: &str = "--video-action-worker";
const START_TIMEOUT: Duration = Duration::from_secs(90);
const FRAME_TIMEOUT: Duration = Duration::from_secs(90);
const CANCEL_POLL: Duration = Duration::from_millis(50);

#[derive(serde::Deserialize, serde::Serialize)]
pub(super) enum Reply {
    Ready { gpu: bool },
    Frame(Result<String, String>),
    Failed(String),
}

/// Serve local inference requests when the desktop executable is launched in worker mode.
pub fn run_if_requested() -> bool {
    let mut args = std::env::args_os().skip(1);
    if !args.next().is_some_and(|arg| arg == WORKER_FLAG) {
        return false;
    }
    let mut output = BufWriter::new(io::stdout());
    let result = match args.next() {
        Some(cache_dir) => {
            let variant = args
                .next()
                .and_then(|arg| arg.into_string().ok())
                .as_deref()
                .and_then(ModelVariant::from_worker_arg);
            let cpu_only = args.next().is_some_and(|arg| arg == "cpu");
            match variant {
                Some(variant) => serve(Path::new(&cache_dir), variant, cpu_only, &mut output),
                None => Err("The vision worker requires a supported model selection.".into()),
            }
        }
        None => Err("The vision worker requires a model cache folder.".into()),
    };
    if let Err(error) = result {
        let _ = send_reply(&mut output, Reply::Failed(error));
    }
    true
}

fn serve(
    cache_dir: &Path,
    variant: ModelVariant,
    cpu_only: bool,
    output: &mut impl Write,
) -> Result<(), String> {
    let (sender, frames) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("scrupulous-studio-vision-input".into())
        .spawn(move || {
            for line in io::stdin().lock().lines() {
                let Some(frame) = line
                    .ok()
                    .and_then(|line| serde_json::from_str::<OsString>(&line).ok())
                else {
                    break;
                };
                if sender.send(PathBuf::from(frame)).is_err() {
                    return;
                }
            }
            // Let the inference thread release its native resources when the app exits.
            // A forcibly quit app may leave a worker blocked in a native call.
            drop(sender);
            thread::sleep(START_TIMEOUT.max(FRAME_TIMEOUT));
            std::process::abort();
        })
        .map_err(|error| format!("Could not receive frame requests. {error}"))?;
    model::serve(cache_dir, variant, cpu_only, frames, |reply| {
        send_reply(output, reply)
    })
}

fn send_reply(output: &mut impl Write, reply: Reply) -> Result<(), String> {
    serde_json::to_writer(&mut *output, &reply).map_err(|error| error.to_string())?;
    output
        .write_all(b"\n")
        .and_then(|()| output.flush())
        .map_err(|error| error.to_string())
}

pub(super) fn draft(
    cache_dir: &Path,
    variant: ModelVariant,
    targets: Vec<Target>,
    cancelled: &AtomicBool,
    notify: &(impl Fn(Message) + Sync),
) -> Result<(), String> {
    model::prepare_model(cache_dir, variant, cancelled, notify)?;
    let executable = std::env::current_exe()
        .map_err(|error| format!("Could not locate Scrupulous’s vision worker. {error}"))?;
    draft_targets(
        &executable,
        cache_dir,
        variant,
        targets,
        cancelled,
        notify,
        FRAME_TIMEOUT,
    )
}

fn draft_targets(
    executable: &Path,
    cache_dir: &Path,
    variant: ModelVariant,
    targets: Vec<Target>,
    cancelled: &AtomicBool,
    notify: &impl Fn(Message),
    frame_timeout: Duration,
) -> Result<(), String> {
    let mut worker = None::<VisionWorker>;
    let mut cpu_only = false;
    for target in targets {
        let mut retrying = false;
        let result = loop {
            if cancelled.load(Ordering::Relaxed) {
                return Ok(());
            }
            let active = if let Some(active) = &mut worker {
                active
            } else {
                notify(Message::Progress(Progress::Loading));
                match VisionWorker::start(executable, cache_dir, variant, cpu_only, cancelled) {
                    Ok(started) => worker.insert(started),
                    Err(_) if cancelled.load(Ordering::Relaxed) => return Ok(()),
                    Err(_) if !cpu_only => {
                        cpu_only = true;
                        continue;
                    }
                    Err(error) => return Err(error),
                }
            };
            notify(Message::Progress(Progress::Drafting {
                cue_index: target.cue_index,
                retrying,
            }));
            match active.describe(&target.frame, frame_timeout, cancelled) {
                Ok(result) => break result,
                Err(error) => {
                    let try_cpu = active.gpu;
                    worker = None;
                    if try_cpu {
                        cpu_only = true;
                        retrying = true;
                        continue;
                    }
                    break Err(error);
                }
            }
        };
        if cancelled.load(Ordering::Relaxed) {
            return Ok(());
        }
        notify(Message::Frame(target.cue_index, result));
    }
    Ok(())
}

struct VisionWorker {
    child: Child,
    replies: Receiver<Result<Reply, String>>,
    gpu: bool,
}

impl VisionWorker {
    fn start(
        executable: &Path,
        cache_dir: &Path,
        variant: ModelVariant,
        cpu_only: bool,
        cancelled: &AtomicBool,
    ) -> Result<Self, String> {
        let (sender, replies) = mpsc::sync_channel(1);
        let mut command = Command::new(executable);
        command
            .arg(WORKER_FLAG)
            .arg(cache_dir)
            .arg(variant.worker_arg())
            .arg(if cpu_only { "cpu" } else { "auto" })
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let child = command
            .spawn()
            .map_err(|error| format!("Could not start the vision worker. {error}"))?;
        let mut worker = Self {
            child,
            replies,
            gpu: false,
        };
        let stdout = worker
            .child
            .stdout
            .take()
            .ok_or("The vision worker has no response stream.")?;
        thread::Builder::new()
            .name("scrupulous-studio-vision-output".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let reply = line.map_err(|error| error.to_string()).and_then(|line| {
                        serde_json::from_str(&line).map_err(|error| error.to_string())
                    });
                    if sender.send(reply).is_err() {
                        break;
                    }
                }
            })
            .map_err(|error| format!("Could not read vision worker responses. {error}"))?;
        worker.gpu = match worker.wait_for_reply(START_TIMEOUT, cancelled)? {
            Reply::Ready { gpu } => gpu,
            Reply::Failed(error) => return Err(error),
            Reply::Frame(_) => return Err("The vision worker sent a draft before loading.".into()),
        };
        Ok(worker)
    }

    fn describe(
        &mut self,
        frame: &Path,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<Result<String, String>, String> {
        let input = self
            .child
            .stdin
            .as_mut()
            .ok_or("The vision worker has no request stream.")?;
        let mut request =
            serde_json::to_vec(frame.as_os_str()).map_err(|error| error.to_string())?;
        request.push(b'\n');
        input
            .write_all(&request)
            .map_err(|error| format!("Could not send the frame to the vision worker. {error}"))?;
        match self.wait_for_reply(timeout, cancelled)? {
            Reply::Frame(result) => Ok(result),
            Reply::Failed(error) => Err(error),
            Reply::Ready { .. } => {
                Err("The vision worker restarted before it returned a draft.".into())
            }
        }
    }

    fn wait_for_reply(&self, timeout: Duration, cancelled: &AtomicBool) -> Result<Reply, String> {
        let started = Instant::now();
        loop {
            if cancelled.load(Ordering::Relaxed) {
                return Err("Drafting cancelled.".into());
            }
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err("The vision worker timed out.".into());
            }
            match self.replies.recv_timeout(remaining.min(CANCEL_POLL)) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("The vision worker stopped before it responded.".into());
                }
            }
        }
    }
}

impl Drop for VisionWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::{cell::RefCell, fs, os::unix::fs::PermissionsExt};

    fn fake_worker(dir: &Path, script: &str) -> PathBuf {
        let executable = dir.join("vision-worker");
        fs::write(&executable, format!("#!/bin/sh\n{script}")).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        executable
    }

    #[test]
    fn batch_keeps_completed_drafts_and_continues_after_a_stalled_frame() {
        let dir = tempfile::tempdir().unwrap();
        let stalled_frame = OsString::from("114.jpg");
        let stalled_request = serde_json::to_string(&stalled_frame).unwrap();
        let executable = fake_worker(
            dir.path(),
            &format!(
                r#"
            printf '%s\n' '{{"Ready":{{"gpu":false}}}}'
            while IFS= read -r frame; do
                if [ "$frame" = '{stalled_request}' ]; then exec sleep 20; fi
                printf '%s\n' '{{"Frame":{{"Ok":"She grips the rail."}}}}'
            done
        "#
            ),
        );
        let targets = (0..132)
            .map(|cue_index| Target {
                cue_index,
                frame: format!("{cue_index}.jpg").into(),
            })
            .collect();
        let drafts = RefCell::new(Vec::new());
        let result = draft_targets(
            &executable,
            dir.path(),
            ModelVariant::Small,
            targets,
            &AtomicBool::new(false),
            &|message| {
                if let Message::Frame(index, result) = message {
                    drafts.borrow_mut().push((index, result));
                }
            },
            Duration::from_millis(400),
        );
        assert_eq!(result, Ok(()));
        let drafts = drafts.into_inner();
        assert_eq!(drafts.len(), 132);
        for (index, (cue_index, result)) in drafts.into_iter().enumerate() {
            assert_eq!(cue_index, index);
            if index == 114 {
                assert_eq!(result, Err("The vision worker timed out.".into()));
            } else {
                assert_eq!(result.as_deref(), Ok("She grips the rail."));
            }
        }
    }

    #[test]
    fn stalled_gpu_frame_retries_on_cpu() {
        let dir = tempfile::tempdir().unwrap();
        let executable = fake_worker(
            dir.path(),
            r#"
            if [ "$4" = auto ]; then
                printf '%s\n' '{"Ready":{"gpu":true}}'
                IFS= read -r frame
                exec sleep 20
            fi
            printf '%s\n' '{"Ready":{"gpu":false}}'
            IFS= read -r frame
            printf '%s\n' '{"Frame":{"Ok":"She grips the rail."}}'
        "#,
        );
        let events = RefCell::new(Vec::new());
        assert_eq!(
            draft_targets(
                &executable,
                dir.path(),
                ModelVariant::Small,
                vec![Target {
                    cue_index: 0,
                    frame: "frame.jpg".into(),
                }],
                &AtomicBool::new(false),
                &|message| events.borrow_mut().push(message),
                Duration::from_millis(400)
            ),
            Ok(())
        );
        let events = events.into_inner();
        assert!(events.iter().any(|event| matches!(
            event,
            Message::Progress(Progress::Drafting {
                cue_index: 0,
                retrying: true
            })
        )));
        assert!(
            matches!(events.last(), Some(Message::Frame(0, Ok(text))) if text == "She grips the rail.")
        );
    }

    #[test]
    fn cancellation_stops_a_worker_waiting_on_a_frame() {
        let dir = tempfile::tempdir().unwrap();
        let executable = fake_worker(
            dir.path(),
            r#"
            printf '%s\n' '{"Ready":{"gpu":false}}'
            IFS= read -r frame
            exec sleep 20
        "#,
        );
        let cancelled = AtomicBool::new(false);
        let mut worker = VisionWorker::start(
            &executable,
            dir.path(),
            ModelVariant::Small,
            false,
            &cancelled,
        )
        .unwrap();
        let start = Instant::now();
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(100));
                cancelled.store(true, Ordering::Relaxed);
            });
            assert_eq!(
                worker.describe(Path::new("frame.jpg"), Duration::from_secs(3), &cancelled),
                Err("Drafting cancelled.".into())
            );
        });
        drop(worker);
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
