//! Recorded typing cues and streamed Rainy Cafe ambient soundscapes,
//! played on a bounded background audio worker without internet access.
use crate::{
    MusicalInstrument, MusicalNote, SoundscapeSettings, TypewriterAudioSettings, TypewriterSound,
    mp3::StreamDecoder,
};
use rodio::{DeviceSinkBuilder, Player, Source, buffer::SamplesBuffer};
use scrupulous_playback_wav::decode as decode_wav;
use std::{
    num::{NonZeroU16, NonZeroU32},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const KEY: &[u8] = include_bytes!("../assets/sounds/keyany.wav");
const RETURN: &[u8] = include_bytes!("../assets/sounds/keyenter.wav");
const PIANO: &[u8] = include_bytes!("../assets/sounds/musical-keys/steinway.wav");
const GUITAR: &[u8] = include_bytes!("../assets/sounds/musical-keys/steel-guitar.wav");
const HARPSICHORD: &[u8] = include_bytes!("../assets/sounds/musical-keys/harpsichord.wav");
const XYLOPHONE: &[u8] = include_bytes!("../assets/sounds/musical-keys/xylophone.wav");
const RAIN: &[u8] = include_bytes!("../assets/sounds/soundscapes/rain.mp3");
const CAFE: &[u8] = include_bytes!("../assets/sounds/soundscapes/cafe.mp3");
const FIRE: &[u8] = include_bytes!("../assets/sounds/soundscapes/fire.mp3");
const THUNDER: &[u8] = include_bytes!("../assets/sounds/soundscapes/thunder.mp3");
const WIND: &[u8] = include_bytes!("../assets/sounds/soundscapes/wind.mp3");

const VOICES: usize = 16;
const NOTE_DURATION: Duration = Duration::from_millis(500);

struct Event {
    sound: TypewriterSound,
    time: Instant,
    preview: bool,
}

enum AudioCommand {
    Typewriter(Event),
    MusicalNote {
        instrument: MusicalInstrument,
        note: MusicalNote,
        time: Instant,
    },
    Soundscape {
        settings: SoundscapeSettings,
        typing_active: bool,
    },
}

struct Worker {
    commands: SyncSender<AudioCommand>,
    status: Receiver<Result<(), String>>,
    typewriter_gain: Arc<AtomicU32>,
    ready: bool,
}

/// A background player for the bundled ambient tracks and recorded typing cues.
#[derive(Default)]
pub struct Audio {
    worker: Option<Worker>,
    worker_thread: Option<JoinHandle<()>>,
    retired_workers: Vec<JoinHandle<()>>,
    shutdown: Option<Arc<AtomicBool>>,
    enabled: bool,
    failed: bool,
    preview_until: Option<Instant>,
}

fn decode(bytes: &'static [u8]) -> Result<SamplesBuffer, String> {
    let decoder = decode_wav(bytes).map_err(|e| e.to_string())?;
    Ok(SamplesBuffer::new(
        decoder.channels(),
        decoder.sample_rate(),
        decoder.collect::<Vec<_>>(),
    ))
}

fn instrument_recordings(instrument: MusicalInstrument) -> &'static [u8] {
    match instrument {
        MusicalInstrument::Piano => PIANO,
        MusicalInstrument::Guitar => GUITAR,
        MusicalInstrument::Harpsichord => HARPSICHORD,
        MusicalInstrument::Xylophone => XYLOPHONE,
    }
}

fn decode_musical_note(
    instrument: MusicalInstrument,
    note: MusicalNote,
) -> Result<SamplesBuffer, String> {
    let mut decoder = decode_wav(instrument_recordings(instrument)).map_err(|e| e.to_string())?;
    decoder
        .try_seek(NOTE_DURATION * u32::from(note.0))
        .map_err(|e| e.to_string())?;
    let channels = decoder.channels();
    let rate = decoder.sample_rate();
    let frames_per_note = rate.get() as usize * NOTE_DURATION.as_millis() as usize / 1000;
    let samples_per_note = frames_per_note * usize::from(channels.get());
    let samples: Vec<_> = decoder.take(samples_per_note).collect();
    if samples.len() != samples_per_note {
        return Err(format!(
            "{} recording for MIDI note {} is incomplete",
            instrument.label(),
            note.midi_number()
        ));
    }
    Ok(SamplesBuffer::new(channels, rate, samples))
}

impl Audio {
    /// Whether the latest update observed a successfully opened output device.
    pub fn is_ready(&self) -> bool {
        self.worker.as_ref().is_some_and(|worker| worker.ready)
    }

    /// Device creation, decoding and mixing never run on the editor thread.
    pub fn update(
        &mut self,
        typewriter: TypewriterAudioSettings,
        sounds: Vec<TypewriterSound>,
        typewriter_preview: bool,
        soundscapes: SoundscapeSettings,
        typing_active: bool,
    ) -> Option<String> {
        self.update_with_musical_keys(
            typewriter,
            sounds,
            typewriter_preview,
            soundscapes,
            typing_active,
            Vec::new(),
        )
    }

    /// Update playback and queue recorded notes for Musical Keys.
    pub fn update_with_musical_keys(
        &mut self,
        typewriter: TypewriterAudioSettings,
        sounds: Vec<TypewriterSound>,
        typewriter_preview: bool,
        soundscapes: SoundscapeSettings,
        typing_active: bool,
        notes: Vec<MusicalNote>,
    ) -> Option<String> {
        self.reap_finished_workers();
        let tw_active = typewriter.enabled && typewriter.volume > 0.0;
        let musical_keys_active = soundscapes.musical_keys_active();
        let sc_active = soundscapes.enabled
            && soundscapes.master_volume > 0.0
            && (soundscapes.rain_enabled && soundscapes.rain_volume > 0.0
                || soundscapes.cafe_enabled && soundscapes.cafe_volume > 0.0
                || soundscapes.fire_enabled && soundscapes.fire_volume > 0.0
                || soundscapes.thunder_enabled && soundscapes.thunder_volume > 0.0
                || soundscapes.wind_enabled && soundscapes.wind_volume > 0.0);

        let test = typewriter_preview && !sounds.is_empty();
        if test {
            self.preview_until = Some(Instant::now() + Duration::from_millis(650));
        }
        let preview = self
            .preview_until
            .is_some_and(|until| until > Instant::now());

        let active = tw_active || sc_active || musical_keys_active || preview;
        if active != self.enabled {
            self.failed = false;
            self.enabled = active;
        }

        let tw_gain = if tw_active || preview {
            typewriter.volume
        } else {
            0.0
        };

        if !active {
            self.stop_worker();
            return None;
        }

        if self.worker.is_none() && (!self.failed || test) {
            let (commands, rx) = mpsc::sync_channel(64);
            let (status_tx, status) = mpsc::sync_channel(8);
            let typewriter_gain = Arc::new(AtomicU32::new(tw_gain.to_bits()));
            let worker_gain = typewriter_gain.clone();
            let shutdown = Arc::new(AtomicBool::new(false));
            let worker_shutdown = Arc::clone(&shutdown);
            match std::thread::Builder::new()
                .name("scrupulous-soundscapes".into())
                .spawn(move || {
                    if let Err(e) = run(rx, worker_gain, &worker_shutdown, &status_tx) {
                        let _ = status_tx.try_send(Err(e));
                    }
                }) {
                Ok(thread) => {
                    self.worker = Some(Worker {
                        commands,
                        status,
                        typewriter_gain,
                        ready: false,
                    });
                    self.worker_thread = Some(thread);
                    self.shutdown = Some(shutdown);
                }
                Err(e) => {
                    self.failed = true;
                    return Some(format!("Audio unavailable: {e}"));
                }
            }
        }

        let worker = self.worker.as_mut()?;
        worker
            .typewriter_gain
            .store(tw_gain.to_bits(), Ordering::Relaxed);

        let mut message = None;
        let mut failed = false;
        while let Ok(result) = worker.status.try_recv() {
            match result {
                Ok(()) => worker.ready = true,
                Err(e) => {
                    failed = true;
                    message = Some(format!(
                        "Audio unavailable: {e}. Use a Test button or toggle to retry."
                    ));
                }
            }
        }

        let _ = worker.commands.try_send(AudioCommand::Soundscape {
            settings: soundscapes,
            typing_active,
        });

        if tw_gain > 0.0 {
            for sound in sounds {
                let _ = worker.commands.try_send(AudioCommand::Typewriter(Event {
                    sound,
                    time: Instant::now(),
                    preview,
                }));
            }
        }

        if musical_keys_active {
            for note in notes {
                let _ = worker.commands.try_send(AudioCommand::MusicalNote {
                    instrument: soundscapes.musical_keys_instrument,
                    note,
                    time: Instant::now(),
                });
            }
        }

        if failed {
            self.stop_worker();
            self.failed = true;
        }
        message
    }

    fn stop_worker(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            shutdown.store(true, Ordering::Release);
        }
        self.worker.take();
        if let Some(thread) = self.worker_thread.take() {
            self.retired_workers.push(thread);
        }
        self.reap_finished_workers();
    }

    fn reap_finished_workers(&mut self) {
        let mut index = 0;
        while index < self.retired_workers.len() {
            if self.retired_workers[index].is_finished() {
                let thread = self.retired_workers.swap_remove(index);
                let _ = thread.join();
            } else {
                index += 1;
            }
        }
        if self.retired_workers.capacity() > self.retired_workers.len().saturating_mul(4).max(8) {
            self.retired_workers.shrink_to_fit();
        }
    }

    fn join_workers(&mut self) {
        self.stop_worker();
        for thread in self.retired_workers.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.join_workers();
    }
}

struct AmbientTrack {
    bytes: &'static [u8],
    player: Player,
    loaded: bool,
}

/// Decodes one MPEG Layer III frame at a time and loops the compressed bytes in place.
///
/// Soundscapes stay compressed in the executable and only the current decoded frame is buffered.
struct Mp3LoopSource<'a> {
    decoder: StreamDecoder<'a>,
    channels: NonZeroU16,
    sample_rate: NonZeroU32,
}

impl<'a> Mp3LoopSource<'a> {
    fn new(bytes: &'a [u8]) -> Result<Self, String> {
        let decoder = StreamDecoder::new(bytes)
            .map_err(|error| error.to_string())?
            .looped();
        let channels = u16::try_from(decoder.channels())
            .ok()
            .and_then(NonZeroU16::new)
            .ok_or_else(|| "MP3 has an invalid channel count".to_string())?;
        let sample_rate = NonZeroU32::new(decoder.sample_rate())
            .ok_or_else(|| "MP3 has an invalid sample rate".to_string())?;
        Ok(Self {
            decoder,
            channels,
            sample_rate,
        })
    }
}

impl Iterator for Mp3LoopSource<'_> {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        self.decoder.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.decoder.size_hint()
    }
}

impl Source for Mp3LoopSource<'_> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

fn run(
    commands: Receiver<AudioCommand>,
    typewriter_gain: Arc<AtomicU32>,
    shutdown: &AtomicBool,
    status: &mpsc::SyncSender<Result<(), String>>,
) -> Result<(), String> {
    let key = decode(KEY)?;
    let carriage_return = decode(RETURN)?;
    let stream_status = status.clone();
    let builder = DeviceSinkBuilder::from_default_device().map_err(|e| e.to_string())?;
    // ALSA plugins such as PipeWire can require device-selected periods.
    #[cfg(target_os = "linux")]
    let builder = builder.with_buffer_size(rodio::cpal::BufferSize::Default);
    #[cfg(not(target_os = "linux"))]
    let builder = builder.with_buffer_size(rodio::cpal::BufferSize::Fixed(512));
    let mut device = builder
        .with_error_callback(move |e| {
            let _ = stream_status.try_send(Err(e.to_string()));
        })
        .open_sink_or_fallback()
        .map_err(|e| e.to_string())?;
    device.log_on_drop(false);

    let players: Vec<_> = (0..VOICES)
        .map(|_| Player::connect_new(device.mixer()))
        .collect();
    let mut musical_players: Vec<Player> = Vec::new();
    let mut musical_notes = [const { None }; MusicalNote::KEYS.len()];
    let mut cached_instrument = MusicalInstrument::default();
    let mut musical_gain = 0.0;

    let mut rain = AmbientTrack {
        bytes: RAIN,
        player: Player::connect_new(device.mixer()),
        loaded: false,
    };
    let mut cafe = AmbientTrack {
        bytes: CAFE,
        player: Player::connect_new(device.mixer()),
        loaded: false,
    };
    let mut fire = AmbientTrack {
        bytes: FIRE,
        player: Player::connect_new(device.mixer()),
        loaded: false,
    };
    let mut thunder = AmbientTrack {
        bytes: THUNDER,
        player: Player::connect_new(device.mixer()),
        loaded: false,
    };
    let mut wind = AmbientTrack {
        bytes: WIND,
        player: Player::connect_new(device.mixer()),
        loaded: false,
    };

    let _ = status.try_send(Ok(()));

    let mut soundscape_settings = SoundscapeSettings::default();
    let mut last_typing = Instant::now();
    let mut current_fade: f32 = 0.0;

    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        let tw_volume = f32::from_bits(typewriter_gain.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        for player in &players {
            player.set_volume(tw_volume * 0.65);
        }

        match commands.recv_timeout(Duration::from_millis(20)) {
            Ok(cmd) => {
                let mut handle_cmd = |cmd| -> Result<(), String> {
                    match cmd {
                        AudioCommand::Typewriter(event) => {
                            if (event.preview || event.time.elapsed() < Duration::from_millis(100))
                                && tw_volume > 0.0
                                && let Some(player) = players.iter().find(|p| p.empty())
                            {
                                player.append(match event.sound {
                                    TypewriterSound::Key => key.clone(),
                                    TypewriterSound::Return => carriage_return.clone(),
                                });
                            }
                        }
                        AudioCommand::MusicalNote {
                            instrument,
                            note,
                            time,
                        } => {
                            if musical_gain > 0.0
                                && time.elapsed() < Duration::from_millis(100)
                                && let Some(player) = musical_players.iter().find(|p| p.empty())
                            {
                                if instrument != cached_instrument {
                                    musical_notes.fill(None);
                                    cached_instrument = instrument;
                                }
                                let cached = &mut musical_notes[usize::from(note.0)];
                                let samples = match cached {
                                    Some(samples) => SamplesBuffer::clone(samples),
                                    None => {
                                        let samples = decode_musical_note(instrument, note)?;
                                        *cached = Some(samples.clone());
                                        samples
                                    }
                                };
                                player.append(samples);
                            }
                        }
                        AudioCommand::Soundscape {
                            settings,
                            typing_active,
                        } => {
                            soundscape_settings = settings;
                            if typing_active {
                                last_typing = Instant::now();
                            }
                            let gain = if settings.musical_keys_active() {
                                settings.master_volume.clamp(0.0, 1.0) * 0.55
                            } else {
                                0.0
                            };
                            if gain != musical_gain {
                                musical_gain = gain;
                                if musical_gain == 0.0 {
                                    musical_players.clear();
                                } else if musical_players.is_empty() {
                                    musical_players.extend(
                                        (0..VOICES).map(|_| Player::connect_new(device.mixer())),
                                    );
                                }
                                for player in &musical_players {
                                    player.set_volume(musical_gain);
                                }
                            }
                        }
                    }
                    Ok(())
                };
                handle_cmd(cmd)?;
                while !shutdown.load(Ordering::Acquire) {
                    let Ok(next) = commands.try_recv() else {
                        break;
                    };
                    handle_cmd(next)?;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if shutdown.load(Ordering::Acquire) {
            break;
        }

        let master = if soundscape_settings.enabled {
            soundscape_settings.master_volume.clamp(0.0, 1.0)
        } else {
            0.0
        };

        let target_fade = if !soundscape_settings.enabled || master <= 0.0 {
            0.0
        } else if !soundscape_settings.typing_only {
            1.0
        } else if last_typing.elapsed() < Duration::from_millis(3500) {
            1.0
        } else {
            0.0
        };

        if current_fade < target_fade {
            current_fade = (current_fade + 0.08).min(target_fade);
        } else if current_fade > target_fade {
            current_fade = (current_fade - 0.02).max(target_fade);
        }

        let mut tracks: [(&mut AmbientTrack, bool, f32); 5] = [
            (
                &mut rain,
                soundscape_settings.rain_enabled,
                soundscape_settings.rain_volume,
            ),
            (
                &mut cafe,
                soundscape_settings.cafe_enabled,
                soundscape_settings.cafe_volume,
            ),
            (
                &mut fire,
                soundscape_settings.fire_enabled,
                soundscape_settings.fire_volume,
            ),
            (
                &mut thunder,
                soundscape_settings.thunder_enabled,
                soundscape_settings.thunder_volume,
            ),
            (
                &mut wind,
                soundscape_settings.wind_enabled,
                soundscape_settings.wind_volume,
            ),
        ];

        for (track, enabled, vol) in &mut tracks {
            let effective = if *enabled { vol.clamp(0.0, 1.0) } else { 0.0 };
            let final_vol = master * effective * current_fade;
            if final_vol > 0.001 {
                if !track.loaded {
                    // Decode frames on demand and restart the compressed source at EOF.
                    let source = Mp3LoopSource::new(track.bytes)?;
                    track.player.append(source);
                    track.loaded = true;
                }
                track.player.set_volume(final_vol);
                if track.player.is_paused() {
                    track.player.play();
                }
            } else if track.loaded {
                track.player.set_volume(0.0);
                if !track.player.is_paused() {
                    track.player.pause();
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn original_recordings_decode_once_with_distinct_return_and_key_durations() {
        let key = decode(KEY).unwrap();
        let ret = decode(RETURN).unwrap();
        assert_eq!(key.channels().get(), 2);
        assert_eq!(key.sample_rate().get(), 44100);
        assert_eq!(key.clone().count(), 23776);
        assert_eq!(ret.clone().count(), 49152);
        assert!(key.total_duration().unwrap() < ret.total_duration().unwrap());
        assert!(key.clone().any(|v| v.abs() > 0.1));
        assert!(ret.clone().any(|v| v.abs() > 0.1));
    }

    #[test]
    fn each_printable_ascii_key_maps_to_a_unique_pitch() {
        let mut pitches = std::collections::BTreeSet::new();
        for character in ' '..='~' {
            let note = MusicalNote::for_character(character).unwrap();
            assert_eq!(
                MusicalNote::for_character(character.to_ascii_lowercase()),
                Some(note)
            );
            if !character.is_ascii_lowercase() {
                assert!(
                    pitches.insert(note.midi_number()),
                    "Duplicate pitch for {character}"
                );
            }
        }
        assert_eq!(
            pitches.into_iter().collect::<Vec<_>>(),
            (26..=94).collect::<Vec<_>>()
        );
        assert_eq!(MusicalNote::for_character('\n'), None);
    }

    #[test]
    fn each_instrument_has_stereo_recordings_for_every_pitch() {
        for instrument in MusicalInstrument::ALL {
            let bank = decode_wav(instrument_recordings(instrument)).unwrap();
            assert_eq!(bank.total_duration(), Some(NOTE_DURATION * 69));
            let rate = bank.sample_rate();
            for character in MusicalNote::KEYS.chars() {
                let note = MusicalNote::for_character(character).unwrap();
                let source = decode_musical_note(instrument, note).unwrap();
                assert_eq!(source.channels().get(), 2);
                assert_eq!(source.sample_rate(), rate);
                assert_eq!(source.total_duration(), Some(NOTE_DURATION));
                assert!(
                    source
                        .take(rate.get() as usize / 5)
                        .any(|sample| sample.abs() > 0.02)
                );
            }
        }
    }

    #[test]
    fn musical_keys_dispatch_without_ambient_layers_and_obey_mute() {
        let (commands, rx) = mpsc::sync_channel(4);
        let (_status_tx, status) = mpsc::channel();
        let mut audio = Audio::default();
        audio.worker = Some(Worker {
            commands,
            status,
            typewriter_gain: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            ready: false,
        });
        let mut settings = SoundscapeSettings {
            enabled: true,
            rain_enabled: false,
            cafe_enabled: false,
            musical_keys_enabled: true,
            ..Default::default()
        };
        let note = MusicalNote::for_character('A').unwrap();
        for instrument in MusicalInstrument::ALL {
            settings.musical_keys_instrument = instrument;
            audio.update_with_musical_keys(
                TypewriterAudioSettings::default(),
                Vec::new(),
                false,
                settings,
                true,
                vec![note],
            );
            assert!(matches!(rx.try_recv(), Ok(AudioCommand::Soundscape { .. })));
            assert!(matches!(
                rx.try_recv(),
                Ok(AudioCommand::MusicalNote { note: queued, instrument: selected, .. })
                    if queued == note && selected == instrument
            ));
        }

        settings.master_volume = 0.0;
        audio.update_with_musical_keys(
            TypewriterAudioSettings::default(),
            Vec::new(),
            false,
            settings,
            true,
            vec![note],
        );
        assert!(audio.worker.is_none());
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn streaming_decoder_restarts_without_retaining_the_decoded_recording() {
        let expected: Vec<_> = decode_wav(KEY).unwrap().collect();
        let mut looping = rodio::Decoder::new_looped(std::io::Cursor::new(KEY)).unwrap();
        assert_eq!(looping.total_duration(), None);
        for _ in 0..3 {
            let samples: Vec<_> = looping.by_ref().take(expected.len()).collect();
            assert_eq!(samples, expected);
        }
    }

    #[test]
    fn audio_dispatch_is_bounded_nonblocking_and_stops_on_mute() {
        let (commands, rx) = mpsc::sync_channel(2);
        let (_status_tx, status) = mpsc::channel();
        let typewriter_gain = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let mut audio = Audio::default();
        audio.worker = Some(Worker {
            commands,
            status,
            typewriter_gain: typewriter_gain.clone(),
            ready: false,
        });
        let settings = TypewriterAudioSettings {
            enabled: true,
            volume: 0.25,
        };
        audio.update(
            settings,
            vec![TypewriterSound::Key, TypewriterSound::Return],
            false,
            SoundscapeSettings::default(),
            false,
        );
        match rx.try_recv().unwrap() {
            AudioCommand::Soundscape { .. } => {}
            _ => panic!("Expected soundscape sync"),
        }
        match rx.try_recv().unwrap() {
            AudioCommand::Typewriter(event) => assert_eq!(event.sound, TypewriterSound::Key),
            _ => panic!("Expected typewriter event"),
        }
        assert!(rx.try_recv().is_err());
        assert_eq!(
            f32::from_bits(typewriter_gain.load(Ordering::Relaxed)),
            0.25
        );
        audio.update(
            TypewriterAudioSettings::default(),
            Vec::new(),
            false,
            SoundscapeSettings::default(),
            false,
        );
        assert!(audio.worker.is_none());
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn soundscape_starts_worker_and_all_soundscapes_decode() {
        for (name, bytes) in [
            ("rain", RAIN),
            ("cafe", CAFE),
            ("fire", FIRE),
            ("thunder", THUNDER),
            ("wind", WIND),
        ] {
            let decoder = Mp3LoopSource::new(bytes)
                .unwrap_or_else(|e| panic!("Failed to decode {name}: {e}"));
            assert_eq!(decoder.channels().get(), 2, "{name} channels");
            assert_eq!(decoder.sample_rate().get(), 48000, "{name} sample rate");
            // Some recordings start quietly, so check a full second rather than the first samples.
            let samples_per_second =
                decoder.sample_rate().get() as usize * usize::from(decoder.channels().get());
            assert!(
                decoder
                    .take(samples_per_second)
                    .any(|sample| sample.abs() > 0.001),
                "{name} audio"
            );
        }
        let (commands, rx) = mpsc::sync_channel(2);
        let (_status_tx, status) = mpsc::channel();
        let typewriter_gain = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let mut audio = Audio::default();
        audio.worker = Some(Worker {
            commands,
            status,
            typewriter_gain,
            ready: false,
        });
        let sc = SoundscapeSettings {
            enabled: true,
            master_volume: 0.5,
            rain_enabled: true,
            rain_volume: 0.8,
            ..Default::default()
        };
        audio.update(
            TypewriterAudioSettings::default(),
            Vec::new(),
            false,
            sc,
            true,
        );
        match rx.try_recv().unwrap() {
            AudioCommand::Soundscape {
                settings,
                typing_active,
            } => {
                assert!(settings.enabled);
                assert_eq!(settings.master_volume, 0.5);
                assert!(typing_active);
            }
            _ => panic!("Expected soundscape command"),
        }
    }

    #[test]
    fn failed_audio_reports_the_error_and_waits_for_an_explicit_retry() {
        let (commands, _rx) = mpsc::sync_channel(1);
        let (tx, status) = mpsc::channel();
        let typewriter_gain = Arc::new(AtomicU32::new(0.5_f32.to_bits()));
        let mut audio = Audio::default();
        audio.worker = Some(Worker {
            commands,
            status,
            typewriter_gain,
            ready: false,
        });
        let settings = TypewriterAudioSettings {
            enabled: true,
            ..Default::default()
        };
        assert!(!audio.is_ready());
        tx.send(Ok(())).unwrap();
        assert!(
            audio
                .update(
                    settings,
                    Vec::new(),
                    false,
                    SoundscapeSettings::default(),
                    false
                )
                .is_none()
        );
        assert!(audio.is_ready());
        tx.send(Err("No output device".into())).unwrap();
        assert!(
            audio
                .update(
                    settings,
                    Vec::new(),
                    false,
                    SoundscapeSettings::default(),
                    false
                )
                .unwrap()
                .contains("No output device")
        );
        assert!(audio.failed && audio.worker.is_none());
        assert!(!audio.is_ready());
        assert!(
            audio
                .update(
                    settings,
                    vec![TypewriterSound::Key],
                    false,
                    SoundscapeSettings::default(),
                    false
                )
                .is_none()
        );
        assert!(audio.worker.is_none());
    }
}
