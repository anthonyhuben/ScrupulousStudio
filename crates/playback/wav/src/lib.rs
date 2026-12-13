//! WAV decoding and seeking for in-memory recordings.

use rodio::{Decoder, decoder::DecoderError};
use std::io::Cursor;

/// Open a WAV recording without opening an audio device.
pub fn decode<T>(bytes: T) -> Result<Decoder<Cursor<T>>, DecoderError>
where
    T: AsRef<[u8]> + Send + Sync + 'static,
{
    Decoder::new_wav(Cursor::new(bytes))
}
