//! Optional hardware check for both original samples through the native audio worker.
use scrupulous_soundscapes::{Audio, SoundscapeSettings, TypewriterAudioSettings, TypewriterSound};
use std::time::{Duration, Instant};

fn main() -> Result<(), String> {
    let mut player = Audio::default();
    let settings = TypewriterAudioSettings {
        enabled: true,
        ..Default::default()
    };
    let soundscapes = SoundscapeSettings::default();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = player.update(settings, Vec::new(), false, soundscapes, false) {
            return Err(status);
        }
        if player.is_ready() {
            break;
        }
        if Instant::now() >= deadline {
            return Err("Timed out opening the audio device".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    for sound in [TypewriterSound::Key, TypewriterSound::Return] {
        if let Some(status) = player.update(settings, vec![sound], false, soundscapes, true) {
            return Err(status);
        }
        std::thread::sleep(Duration::from_millis(650));
        if let Some(status) = player.update(settings, Vec::new(), false, soundscapes, false) {
            return Err(status);
        }
    }
    println!("Key and carriage-return effects sent through the native audio device.");
    Ok(())
}
