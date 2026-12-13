use serde::{Deserialize, Serialize};

/// Controls for the bundled ambient tracks and Musical Keys.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SoundscapeSettings {
    pub enabled: bool,
    pub master_volume: f32,
    pub rain_enabled: bool,
    pub rain_volume: f32,
    pub cafe_enabled: bool,
    pub cafe_volume: f32,
    pub fire_enabled: bool,
    pub fire_volume: f32,
    pub thunder_enabled: bool,
    pub thunder_volume: f32,
    pub wind_enabled: bool,
    pub wind_volume: f32,
    pub typing_only: bool,
    pub musical_keys_enabled: bool,
    pub musical_keys_instrument: MusicalInstrument,
}

impl Default for SoundscapeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            master_volume: 0.7,
            rain_enabled: true,
            rain_volume: 0.6,
            cafe_enabled: true,
            cafe_volume: 0.5,
            fire_enabled: false,
            fire_volume: 0.4,
            thunder_enabled: false,
            thunder_volume: 0.4,
            wind_enabled: false,
            wind_volume: 0.4,
            typing_only: false,
            musical_keys_enabled: false,
            musical_keys_instrument: MusicalInstrument::default(),
        }
    }
}

impl SoundscapeSettings {
    pub fn musical_keys_active(self) -> bool {
        self.enabled && self.musical_keys_enabled && self.master_volume > 0.0
    }

    pub fn valid(self) -> bool {
        self.master_volume.is_finite()
            && (0.0..=1.0).contains(&self.master_volume)
            && self.rain_volume.is_finite()
            && (0.0..=1.0).contains(&self.rain_volume)
            && self.cafe_volume.is_finite()
            && (0.0..=1.0).contains(&self.cafe_volume)
            && self.fire_volume.is_finite()
            && (0.0..=1.0).contains(&self.fire_volume)
            && self.thunder_volume.is_finite()
            && (0.0..=1.0).contains(&self.thunder_volume)
            && self.wind_volume.is_finite()
            && (0.0..=1.0).contains(&self.wind_volume)
    }
}

/// The instrument played by Musical Keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MusicalInstrument {
    #[default]
    Piano,
    Guitar,
    Harpsichord,
    /// Sounds one octave above the written note.
    Xylophone,
}

impl MusicalInstrument {
    pub const ALL: [Self; 4] = [
        Self::Piano,
        Self::Guitar,
        Self::Harpsichord,
        Self::Xylophone,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Piano => "Piano",
            Self::Guitar => "Guitar",
            Self::Harpsichord => "Harpsichord",
            Self::Xylophone => "Xylophone",
        }
    }
}

/// A pitch selected by the character entered in Musical Keys mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MusicalNote(pub(crate) u8);

impl MusicalNote {
    // Pitches run from D1 to B-flat 6. Letters and frequent punctuation occupy the middle.
    pub(crate) const KEYS: &str = concat!(
        "~`^|{}[]\\<>",
        "0123456789",
        "-'., ",
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "!?\":;_/@#$%&*()+=",
    );

    /// Map printable ASCII to a note. Uppercase and lowercase letters share a pitch.
    pub fn for_character(character: char) -> Option<Self> {
        let key = u8::try_from(character.to_ascii_uppercase()).ok()?;
        Self::KEYS
            .bytes()
            .position(|byte| byte == key)
            .map(|index| Self(index as u8))
    }

    /// Written MIDI pitch of the note (middle C is 60).
    pub fn midi_number(self) -> u8 {
        26 + self.0
    }
}

/// Playback settings for the mechanical typing cues.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypewriterAudioSettings {
    pub enabled: bool,
    pub volume: f32,
}

impl Default for TypewriterAudioSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            volume: 0.5,
        }
    }
}

/// A keystroke or carriage-return playback cue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypewriterSound {
    Key,
    Return,
}
