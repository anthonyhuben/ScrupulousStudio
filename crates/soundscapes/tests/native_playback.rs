#![cfg(feature = "playback")]

use scrupulous_soundscapes::{
    Audio, MusicalNote, SoundscapeSettings, TypewriterAudioSettings, TypewriterSound,
};
use std::time::{Duration, Instant};

/// Requires an output device, which can be an ALSA null PCM on Linux.
#[test]
#[ignore = "requires a native audio output device"]
fn native_worker_plays_ambient_tracks_and_cues() -> Result<(), String> {
    let mut audio = Audio::default();
    let typewriter = TypewriterAudioSettings {
        enabled: true,
        ..Default::default()
    };
    let soundscapes = SoundscapeSettings {
        enabled: true,
        rain_enabled: true,
        cafe_enabled: true,
        fire_enabled: true,
        thunder_enabled: true,
        wind_enabled: true,
        musical_keys_enabled: true,
        ..Default::default()
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !audio.is_ready() {
        if let Some(error) = audio.update(typewriter, Vec::new(), false, soundscapes, true) {
            return Err(error);
        }
        if Instant::now() >= deadline {
            return Err("Timed out opening the native audio device".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        let notes = MusicalNote::for_character('a').into_iter().collect();
        if let Some(error) = audio.update_with_musical_keys(
            typewriter,
            vec![TypewriterSound::Key, TypewriterSound::Return],
            false,
            soundscapes,
            true,
            notes,
        ) {
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}
