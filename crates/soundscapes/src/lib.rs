//! Offline ambient audio, typing cues, MP3 decoding, and native playback.

mod settings;
pub use settings::{
    MusicalInstrument, MusicalNote, SoundscapeSettings, TypewriterAudioSettings, TypewriterSound,
};

#[cfg(feature = "mp3")]
pub use scrupulous_soundscapes_mp3::mp3;

#[cfg(feature = "playback")]
mod playback;
#[cfg(feature = "playback")]
pub use playback::Audio;
