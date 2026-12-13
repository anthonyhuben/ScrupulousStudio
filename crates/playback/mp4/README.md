# Scrupulous MP4 support

This local ISO BMFF reader adapts FilmCraft's MP4 track-selection and sample-timing approach. The
box parser and sample-table implementation are local to Scrupulous and have no dependency on the
temporary FilmCraft source tree.

The reader handles ordinary, non-fragmented MP4 and QuickTime video tracks with `stsz` or compact
`stz2` sample sizes, `stts`, `stsc`, `stco` or `co64`, optional `ctts` and `stss`, and H.264 `avc1`
/ `avc3` configuration. The application decodes progressive 8-bit 4:2:0 H.264 using the local
pure-Rust decoder and exports silent H.264 MP4 videos using its local encoder. Audio samples are
not decoded or exported yet. Fragmented `moof` tracks, HEVC, AV1, 10-bit video, interlaced H.264,
edit lists, and more complex codec configurations are not supported yet.

Use `Mp4File::parse` to read track metadata and sample offsets. Use `write_h264_mp4` to mux a single stream of length-prefixed H.264 samples with uniform durations.

The MP4 parser and muxer source is licensed under MIT OR Apache-2.0. See `LICENSE-MIT` and
`LICENSE-APACHE` in this crate; the H.264 codec source and its notices are in `../h264dec` and
`../h264enc`.
