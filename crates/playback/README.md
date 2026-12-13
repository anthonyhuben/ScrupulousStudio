# Scrupulous-Playback

The Playback crates in Studio’s workspace provide video and audio codecs, containers, and shared bitstream primitives.

| Format | Support |
| --- | --- |
| [H.264](h264dec/README.md) | Decode progressive 8-bit 4:2:0 video and [encode](h264enc/README.md) 8-bit and High 10 4:2:0 video. |
| [MP4](mp4/README.md) | Read non-fragmented MP4 video tracks and mux silent H.264 video. |
| [MKV](mkv/README.md) | Read Matroska container indexes for H.264 video. |
| [MP3](mp3/README.md) | Decode and encode MPEG Layer III frames, with streaming decode. |
| [WAV](wav) | Decode and seek in in-memory recordings through Rodio’s WAV decoder. |

Studio uses these libraries to export screenplay pages as video. Automate uses them for Video Review. Soundscapes uses them for ambient loops, typewriter effects, and Musical Keys.

Run the Playback tests from the Studio workspace root with Rust 1.95 or newer. The tests require no audio device.

```sh
cargo test --locked \
  -p scrupulous-studio-bitstream \
  -p scrupulous-studio-h264dec -p scrupulous-studio-h264enc \
  -p scrupulous-studio-mkv -p scrupulous-studio-mp4 \
  -p scrupulous-soundscapes-mp3 -p scrupulous-playback-wav
```
