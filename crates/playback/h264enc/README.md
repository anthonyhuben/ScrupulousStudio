# scrupulous-studio-h264enc

This is the local Scrupulous adaptation of FilmCraft's pure-Rust H.264 encoder. It was copied into
this crate, renamed for Scrupulous, and wired to the local `scrupulous-studio-bitstream` and MP4 muxing
code. The workspace does not depend on the temporary FilmCraft source tree.

The encoder supports progressive 8-bit 4:2:0 and High 10 4:2:0 profiles with CAVLC/CABAC, rate
control, and frame threading. Its source and notices are available under the MIT and Apache-2.0
licenses in this directory.
