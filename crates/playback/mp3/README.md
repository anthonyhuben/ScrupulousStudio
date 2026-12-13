# scrupulous-soundscapes-mp3

This crate contains Scrupulous's local copy of the MPEG Layer III decoder and encoder used by
FilmCraft through its pinned `craft-audio` dependency (`storytold/craft-libs`, revision
`b577b219e96a1aa8cba5ed2966c6b32ea9cfc7b2`). The codec sources were copied into this project and
adapted to use `scrupulous-studio-bitstream`; they do not load or build anything from FilmCraft or the
`(inspiration)` directory.

`mp3::Decoder` handles MPEG-1, MPEG-2 and MPEG-2.5 Layer III frames, including CBR/VBR streams,
reservoir state and stereo modes. `mp3::StreamDecoder` adds ID3v2 and Xing/VBRI handling and yields
interleaved samples while retaining only one decoded frame. The encoder writes CBR MPEG-1/2 Layer
III frames for supported sample rates and bitrates. It emits a raw frame stream without ID3 or Xing
metadata.

The copied source is licensed under MIT OR Apache-2.0. The upstream license texts are retained as
`LICENSE-MIT` and `LICENSE-APACHE` in this crate.
