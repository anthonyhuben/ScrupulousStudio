# scrupulous-studio-mkv

Scrupulous's bounded Matroska/WebM container indexer. It reads EBML structure, Matroska track
metadata, clusters, `SimpleBlock` and `BlockGroup` entries, and the three block-lacing modes needed
to locate encoded video frames without loading the whole Segment into memory.

The current video path recognizes `V_MPEG4/ISO/AVC` tracks with an AVCDecoderConfigurationRecord
in `CodecPrivate`. It leaves codec decoding to Scrupulous's native H.264 decoder. Other video
codecs, compressed/encrypted tracks, unknown-sized Segment children, and laced H.264 blocks without
`DefaultDuration` or `BlockDuration` return an unsupported or invalid-file error.

The parser follows RFC 8794 (EBML) and Matroska Elements v4, including the Block structure and
lacing rules in the Matroska technical notes. This crate is implemented in Scrupulous and has no
runtime dependency on the temporary inspiration source.
