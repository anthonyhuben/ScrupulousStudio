//! MP4 signature detection adapted from FilmCraft's MP4 source selector.

/// Return whether the bytes begin with a common ISO BMFF or QuickTime top-level box.
pub fn sniff(bytes: &[u8]) -> bool {
    bytes.get(4..8).is_some_and(|kind| {
        matches!(
            kind,
            b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free" | b"skip"
        )
    })
}
