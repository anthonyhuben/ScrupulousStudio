//! Local operating-system speech playback for Table Read.
use scrupulous_studio_ui::{SpeechRequest, SpeechVoice};
use std::{
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::Duration,
};

enum Request {
    Speak(SpeechRequest),
    Stop,
    Shutdown,
}

pub enum Event {
    Voices(Vec<SpeechVoice>, Option<String>),
    Finished(u64, Option<String>),
}

#[derive(Clone)]
enum Backend {
    #[cfg(target_os = "macos")]
    MacSay,
    #[cfg(target_os = "windows")]
    WindowsSpeech,
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    Espeak(String),
}

pub struct SpeechWorker {
    sender: Option<Sender<Request>>,
    receiver: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl SpeechWorker {
    pub fn new() -> Self {
        let (sender, requests) = mpsc::channel();
        let (events, receiver) = mpsc::channel();
        let worker_events = events.clone();
        let worker = thread::Builder::new()
            .name("scrupulous-studio-table-read".into())
            .spawn(move || run(requests, worker_events));
        match worker {
            Ok(thread) => Self {
                sender: Some(sender),
                receiver,
                thread: Some(thread),
            },
            Err(error) => {
                let _ = events.send(Event::Voices(
                    Vec::new(),
                    Some(format!("Could not start local speech: {error}")),
                ));
                Self {
                    sender: None,
                    receiver,
                    thread: None,
                }
            }
        }
    }

    pub fn speak(&self, request: SpeechRequest) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(Request::Speak(request));
        }
    }

    pub fn stop(&self) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(Request::Stop);
        }
    }

    pub fn poll(&self) -> impl Iterator<Item = Event> + '_ {
        std::iter::from_fn(|| self.receiver.try_recv().ok())
    }
}

impl Default for SpeechWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SpeechWorker {
    fn drop(&mut self) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(Request::Shutdown);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(requests: Receiver<Request>, events: Sender<Event>) {
    let backend = discover_backend();
    let (voices, backend_error) = match &backend {
        Ok(backend) => match discover_voices(backend) {
            Ok(voices) => (voices, None),
            Err(error) => (Vec::new(), Some(error)),
        },
        Err(error) => (Vec::new(), Some(error.clone())),
    };
    let _ = events.send(Event::Voices(voices, backend_error));

    let mut active: Option<(Child, u64)> = None;
    loop {
        match requests.recv_timeout(Duration::from_millis(25)) {
            Ok(Request::Speak(request)) => {
                cancel_active(&mut active);
                match backend
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|backend| spawn_speech(backend, &request))
                {
                    Ok(child) => active = Some((child, request.generation)),
                    Err(error) => {
                        let _ = events.send(Event::Finished(request.generation, Some(error)));
                    }
                }
            }
            Ok(Request::Stop) => cancel_active(&mut active),
            Ok(Request::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                cancel_active(&mut active);
                break;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }

        let completion = active
            .as_mut()
            .map(|(child, generation)| child.try_wait().map(|status| (status, *generation)));
        match completion {
            Some(Ok((Some(status), generation))) => {
                let error = (!status.success())
                    .then(|| "The system speech engine could not read this line.".to_string());
                cancel_active(&mut active);
                let _ = events.send(Event::Finished(generation, error));
            }
            Some(Ok((None, _))) | None => {}
            Some(Err(error)) => {
                let generation = active
                    .as_ref()
                    .map(|(_, generation)| *generation)
                    .unwrap_or(0);
                cancel_active(&mut active);
                let _ = events.send(Event::Finished(
                    generation,
                    Some(format!("Could not monitor system speech: {error}")),
                ));
            }
        }
    }
}

fn cancel_active(active: &mut Option<(Child, u64)>) {
    if let Some((mut child, _)) = active.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn discover_backend() -> Result<Backend, String> {
    #[cfg(target_os = "macos")]
    {
        return Ok(Backend::MacSay);
    }
    #[cfg(target_os = "windows")]
    {
        return Ok(Backend::WindowsSpeech);
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        for executable in ["espeak-ng", "espeak"] {
            if Command::new(executable)
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
            {
                return Ok(Backend::Espeak(executable.into()));
            }
        }
        Err("No local speech engine found. Install espeak-ng or espeak to use Table Read.".into())
    }
}

fn discover_voices(backend: &Backend) -> Result<Vec<SpeechVoice>, String> {
    match backend {
        #[cfg(target_os = "macos")]
        Backend::MacSay => {
            let output = Command::new("say")
                .args(["-v", "?"])
                .output()
                .map_err(|error| format!("Could not list macOS voices: {error}"))?;
            let text = String::from_utf8_lossy(&output.stdout);
            Ok(text
                .lines()
                .filter_map(|line| {
                    let parts = line.split_whitespace().collect::<Vec<_>>();
                    let language = parts.iter().position(|part| {
                        part.len() == 5
                            && part.as_bytes().get(2) == Some(&b'_')
                            && part.as_bytes()[..2].iter().all(u8::is_ascii_alphabetic)
                    })?;
                    let id = parts.get(..language)?.join(" ");
                    if id.is_empty() {
                        return None;
                    }
                    Some(SpeechVoice {
                        id: id.clone(),
                        label: id,
                    })
                })
                .collect())
        }
        #[cfg(target_os = "windows")]
        Backend::WindowsSpeech => {
            let output = Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.GetInstalledVoices() | ForEach-Object { $_.VoiceInfo.Name }",
                ])
                .output()
                .map_err(|error| format!("Could not list Windows voices: {error}"))?;
            if !output.status.success() {
                return Err("Windows could not access its installed system voices.".into());
            }
            let text = String::from_utf8_lossy(&output.stdout);
            Ok(text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(|name| SpeechVoice {
                    id: name.to_string(),
                    label: name.to_string(),
                })
                .collect())
        }
        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        Backend::Espeak(executable) => {
            let output = Command::new(executable)
                .arg("--voices")
                .output()
                .map_err(|error| format!("Could not list espeak voices: {error}"))?;
            if !output.status.success() {
                return Err("espeak could not list its installed voices.".into());
            }
            let text = String::from_utf8_lossy(&output.stdout);
            let mut voices = Vec::new();
            for line in text.lines() {
                let parts = line.split_whitespace().collect::<Vec<_>>();
                if parts.len() < 4 || parts[0].parse::<u32>().is_err() {
                    continue;
                }
                let id = parts[3];
                voices.push(SpeechVoice {
                    id: id.to_string(),
                    label: format!("{id} ({})", parts[1]),
                });
            }
            Ok(voices)
        }
    }
}

fn spawn_speech(backend: &Backend, request: &SpeechRequest) -> Result<Child, String> {
    let mut command = match backend {
        #[cfg(target_os = "macos")]
        Backend::MacSay => {
            let mut command = Command::new("say");
            command.args(["-r", &request.words_per_minute.to_string()]);
            if let Some(voice) = request.voice.as_deref().filter(|voice| !voice.is_empty()) {
                command.args(["-v", voice]);
            }
            command.arg(&request.text);
            command
        }
        #[cfg(target_os = "windows")]
        Backend::WindowsSpeech => {
            let script = "$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; if ($env:SCRUPULOUS_STUDIO_TTS_VOICE) { $s.SelectVoice($env:SCRUPULOUS_STUDIO_TTS_VOICE) }; $s.Rate = [Math]::Max(-10, [Math]::Min(10, [int](($env:SCRUPULOUS_STUDIO_TTS_RATE - 175) / 15))); $s.Speak($env:SCRUPULOUS_STUDIO_TTS_TEXT)";
            let mut command = Command::new("powershell.exe");
            command
                .args(["-NoProfile", "-NonInteractive", "-Command", script])
                .env("SCRUPULOUS_STUDIO_TTS_TEXT", &request.text)
                .env(
                    "SCRUPULOUS_STUDIO_TTS_RATE",
                    request.words_per_minute.to_string(),
                );
            if let Some(voice) = request.voice.as_deref() {
                command.env("SCRUPULOUS_STUDIO_TTS_VOICE", voice);
            }
            command
        }
        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        Backend::Espeak(executable) => {
            let mut command = Command::new(executable);
            command.args(["-s", &request.words_per_minute.to_string()]);
            if let Some(voice) = request.voice.as_deref().filter(|voice| !voice.is_empty()) {
                command.args(["-v", voice]);
            }
            command.arg(&request.text);
            command
        }
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Could not start the local speech engine: {error}"))
}
