# Scrupulous H.264 decoder

This crate is a local, modified copy of the H.264 decoder from `craft-video` at
`storytold/craft-libs` commit `b577b219e96a1aa8cba5ed2966c6b32ea9cfc7b2`, which FilmCraft used
through its codec adapter. The implementation is adapted to use Scrupulous's local
`scrupulous-studio-bitstream` crate and is built into this workspace; it does not depend on FilmCraft or
the temporary `(inspiration)` source tree.

It supports progressive 8-bit 4:2:0 Baseline, Main, and High H.264 streams with CAVLC and CABAC,
including I/P/B pictures, frame reordering, multiple slices, and deblocking. High 10, 4:2:2, field
coding, and fragmented MP4 are outside the current MP4 playback path.

The source and notices are available under the MIT and Apache-2.0 licenses in this directory.
