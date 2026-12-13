//! Compare native frame streaming with fully buffered MP3 loops without opening an audio device.
//! Run under `/usr/bin/time -l` on macOS to measure peak resident memory.
use scrupulous_soundscapes::mp3::StreamDecoder;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let buffered = std::env::args().any(|arg| arg == "--buffered");
    let recordings: [&[u8]; 5] = [
        include_bytes!("../assets/sounds/soundscapes/rain.mp3"),
        include_bytes!("../assets/sounds/soundscapes/cafe.mp3"),
        include_bytes!("../assets/sounds/soundscapes/fire.mp3"),
        include_bytes!("../assets/sounds/soundscapes/thunder.mp3"),
        include_bytes!("../assets/sounds/soundscapes/wind.mp3"),
    ];
    let mut streamed: Vec<StreamDecoder<'static>> = Vec::new();
    let mut buffered_tracks: Vec<Vec<f32>> = Vec::new();
    let mut decoded_bytes = 0usize;
    for bytes in recordings {
        let source = StreamDecoder::new(bytes)?;
        let sample_count = source
            .total_samples_hint()
            .ok_or("MP3 stream has no Xing/Info or VBRI sample count")?;
        decoded_bytes = decoded_bytes.saturating_add(sample_count * std::mem::size_of::<f32>());
        let mut source = source.looped();
        if buffered {
            let samples: Vec<_> = source.by_ref().take(sample_count).collect();
            if samples.len() != sample_count {
                return Err("MP3 loop stopped before its reported length".into());
            }
            buffered_tracks.push(samples);
        } else {
            for sample in source.by_ref().take(sample_count) {
                std::hint::black_box(sample);
            }
            streamed.push(source);
        }
    }
    println!(
        "{} looping: five live tracks; {:.1} MiB of decoded audio per pass",
        if buffered { "Buffered" } else { "Streaming" },
        decoded_bytes as f64 / (1024.0 * 1024.0)
    );
    std::hint::black_box((&streamed, &buffered_tracks));
    Ok(())
}
