use std::io::{Read, Seek, SeekFrom};

use crate::reader::Mp4Error;

pub(crate) const MAX_CHILD_BOXES: usize = 100_000;

#[derive(Clone, Copy)]
pub(crate) struct Atom<'a> {
    pub kind: [u8; 4],
    pub payload: &'a [u8],
}

pub(crate) struct BoxHeader {
    pub kind: [u8; 4],
    pub size: u64,
    pub header_size: u64,
    pub end: u64,
}

pub(crate) fn read_header<R: Read + Seek>(
    reader: &mut R,
    offset: u64,
    limit: u64,
) -> Result<BoxHeader, Mp4Error> {
    let remaining = limit
        .checked_sub(offset)
        .ok_or(Mp4Error::Invalid("box starts beyond its parent"))?;
    if remaining < 8 {
        return Err(Mp4Error::Invalid("truncated box header"));
    }
    reader.seek(SeekFrom::Start(offset))?;
    let mut prefix = [0u8; 8];
    reader.read_exact(&mut prefix)?;
    let size32 = u32::from_be_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]);
    let kind = [prefix[4], prefix[5], prefix[6], prefix[7]];
    let mut header_size = 8u64;
    let size = match size32 {
        0 => remaining,
        1 => {
            if remaining < 16 {
                return Err(Mp4Error::Invalid("truncated extended box header"));
            }
            let mut large = [0u8; 8];
            reader.read_exact(&mut large)?;
            header_size = 16;
            u64::from_be_bytes(large)
        }
        value => u64::from(value),
    };
    if kind == *b"uuid" {
        header_size = header_size
            .checked_add(16)
            .ok_or(Mp4Error::Invalid("box header length overflow"))?;
    }
    let end = offset
        .checked_add(size)
        .ok_or(Mp4Error::Invalid("box length overflow"))?;
    if size < header_size || end > limit {
        return Err(Mp4Error::Invalid("box exceeds its parent bounds"));
    }
    Ok(BoxHeader {
        kind,
        size,
        header_size,
        end,
    })
}

pub(crate) fn children(data: &[u8]) -> Result<Vec<Atom<'_>>, Mp4Error> {
    let mut result = Vec::new();
    let mut offset = 0usize;
    while offset < data.len() {
        if result.len() >= MAX_CHILD_BOXES {
            return Err(Mp4Error::Invalid("too many child boxes"));
        }
        let remaining = data.len() - offset;
        if remaining < 8 {
            return Err(Mp4Error::Invalid("truncated child box header"));
        }
        let header = data
            .get(offset..offset + 8)
            .ok_or(Mp4Error::Invalid("truncated child box header"))?;
        let size32 = read_u32(header, 0)?;
        let kind = [header[4], header[5], header[6], header[7]];
        let mut header_size = 8usize;
        let size = match size32 {
            0 => remaining,
            1 => {
                if remaining < 16 {
                    return Err(Mp4Error::Invalid("truncated extended child box header"));
                }
                header_size = 16;
                usize::try_from(read_u64(data, offset + 8)?)
                    .map_err(|_| Mp4Error::Invalid("child box is too large"))?
            }
            value => {
                usize::try_from(value).map_err(|_| Mp4Error::Invalid("child box is too large"))?
            }
        };
        if kind == *b"uuid" {
            header_size = header_size
                .checked_add(16)
                .ok_or(Mp4Error::Invalid("child box header overflow"))?;
        }
        let end = offset
            .checked_add(size)
            .ok_or(Mp4Error::Invalid("child box length overflow"))?;
        if size < header_size || end > data.len() {
            return Err(Mp4Error::Invalid("child box exceeds its parent bounds"));
        }
        result.push(Atom {
            kind,
            payload: data
                .get(offset + header_size..end)
                .ok_or(Mp4Error::Invalid("invalid child box payload"))?,
        });
        offset = end;
    }
    Ok(result)
}

pub(crate) fn find<'a, 'b>(atoms: &'a [Atom<'b>], kind: [u8; 4]) -> Option<&'a Atom<'b>> {
    atoms.iter().find(|atom| atom.kind == kind)
}

pub(crate) fn read_u16(data: &[u8], offset: usize) -> Result<u16, Mp4Error> {
    let bytes = data
        .get(
            offset
                ..offset
                    .checked_add(2)
                    .ok_or(Mp4Error::Invalid("field offset overflow"))?,
        )
        .ok_or(Mp4Error::Invalid("truncated 16-bit field"))?;
    Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
}

pub(crate) fn read_u32(data: &[u8], offset: usize) -> Result<u32, Mp4Error> {
    let bytes = data
        .get(
            offset
                ..offset
                    .checked_add(4)
                    .ok_or(Mp4Error::Invalid("field offset overflow"))?,
        )
        .ok_or(Mp4Error::Invalid("truncated 32-bit field"))?;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub(crate) fn read_i32(data: &[u8], offset: usize) -> Result<i32, Mp4Error> {
    let bytes = data
        .get(
            offset
                ..offset
                    .checked_add(4)
                    .ok_or(Mp4Error::Invalid("field offset overflow"))?,
        )
        .ok_or(Mp4Error::Invalid("truncated signed 32-bit field"))?;
    Ok(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub(crate) fn read_u64(data: &[u8], offset: usize) -> Result<u64, Mp4Error> {
    let bytes = data
        .get(
            offset
                ..offset
                    .checked_add(8)
                    .ok_or(Mp4Error::Invalid("field offset overflow"))?,
        )
        .ok_or(Mp4Error::Invalid("truncated 64-bit field"))?;
    Ok(u64::from_be_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]))
}
