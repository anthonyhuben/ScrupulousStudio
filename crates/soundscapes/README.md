# Scrupulous-Soundscapes

Soundscapes is the Studio workspace crate for offline ambient audio, mechanical typewriter sounds, and Musical Keys. Its background worker mixes five looping MP3 tracks with typewriter cues and recordings of piano, acoustic guitar, harpsichord, or xylophone. It decodes instrument clips on demand and streams the ambient recordings one MP3 frame at a time.

Studio enables the `playback` feature for native audio. Other desktop applications can add Soundscapes as a path dependency.

```toml
[dependencies]
scrupulous-soundscapes = { path = "../ScrupulousStudio/crates/soundscapes" }
```

Create an `Audio` player with `Audio::default()` and call `Audio::update` with the current settings, queued `TypewriterSound` cues, and typing activity. The update returns an error message if audio is unavailable. Disable default features to use the settings and cue types without native playback, or enable just `mp3` to use `mp3::StreamDecoder` without an audio device. Studio’s Playback crates supply the WAV and MP3 format support, including frame-level MP3 decoding and encoding. [Playback codecs and containers](../playback/README.md)

For Musical Keys, enable `SoundscapeSettings::musical_keys_enabled`, select `musical_keys_instrument`, map typed characters with `MusicalNote::for_character`, and pass the queued notes to `Audio::update_with_musical_keys`. All instruments share the same written pitches and follow the master Soundscapes volume. The xylophone sounds an octave higher than written. [Musical Keys recording credits](assets/sounds/musical-keys/README.md)

Build and test from the Studio workspace root with Rust 1.95 or newer. On Linux, native playback uses the ALSA default output device. PipeWire and PulseAudio desktops can provide this through their ALSA plugins. The device selects its buffer size on Linux.

On Debian or Ubuntu, install `libasound2-dev` and `pkg-config` to build. Ensure the desktop audio service and its ALSA plugin are installed and the default output is usable. Flatpak packages request the PulseAudio socket.

```sh
cargo test --locked -p scrupulous-soundscapes --all-targets
cargo run --locked -p scrupulous-soundscapes --example typewriter_audio
cargo run --locked --release -p scrupulous-soundscapes --no-default-features --features mp3 --example soundscape_memory
```

The `typewriter_audio` example opens the default audio device and plays both cues. The `soundscape_memory` example decodes the five tracks without opening an audio device. Pass `-- --buffered` to retain a full pass of decoded audio per track.

To exercise the native worker with ambient tracks, typing cues, and Musical Keys, run `cargo test --locked -p scrupulous-soundscapes --test native_playback -- --ignored` with an output device available. Linux CI runs this test against an ALSA null device. It checks the playback path without producing audible sound.

The code is dual-licensed under MIT and Apache-2.0. The recordings retain their upstream licenses. See the [FocusWriter recordings](assets/sounds/README.md) and [ambient recordings](assets/sounds/soundscapes/README.md) for credits, licensing, and checksums.
