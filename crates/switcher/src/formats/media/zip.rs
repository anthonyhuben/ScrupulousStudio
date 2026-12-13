//! Minimal, self-contained, safe ZIP reader and writer for EPUB, Highland, Celtx, and Adobe Story formats.
use crate::{Error, Result};
use flate2::{Compression, Crc, read::DeflateDecoder, write::DeflateEncoder};
use std::io::{Read, Write};

#[derive(Clone, Debug)]
pub struct ZipEntry {
    pub path: String,
    pub data: Vec<u8>,
}

pub fn find_entry<'a>(entries: &'a [ZipEntry], name: &str) -> Option<&'a [u8]> {
    let target = name.trim_start_matches('/');
    entries
        .iter()
        .find(|e| e.path.trim_start_matches('/') == target)
        .map(|e| e.data.as_slice())
}

pub fn find_entry_matching<F>(entries: &[ZipEntry], predicate: F) -> Option<&ZipEntry>
where
    F: Fn(&str) -> bool,
{
    entries.iter().find(|e| predicate(&e.path))
}

/// Lists package part names without inflating their contents.
///
/// This is useful for format diagnostics: callers can report the presence of images, notes, or
/// other package parts without decompressing data they will not import.
pub fn list_entry_paths(bytes: &[u8]) -> Result<Vec<String>> {
    let mut paths = Vec::new();
    visit_entry_headers(bytes, |_, name| {
        paths.push(String::from_utf8_lossy(name).into_owned());
    })?;
    Ok(paths)
}

/// Whether decoded parts can also be passed through in their original archive.
/// Unspecified attributes and regular files are accepted. Repack other entries
/// as plain files so local names, links, or alternate-path metadata cannot carry over.
pub(crate) fn has_plain_file_headers(bytes: &[u8]) -> bool {
    let mut plain = true;
    visit_entry_headers(bytes, |header, name| {
        let flags = u16::from_le_bytes([header[8], header[9]]);
        let attributes = u32::from_le_bytes([header[38], header[39], header[40], header[41]]);
        let unix_type = (attributes >> 16) & 0o170000;
        let offset = u32::from_le_bytes([header[42], header[43], header[44], header[45]]) as usize;
        let local_header = bytes.get(offset..).and_then(|bytes| bytes.get(..30));
        let local_name = bytes
            .get(offset..)
            .and_then(|bytes| bytes.get(30..30 + name.len()));
        plain &= flags & !0x0800 == 0
            && matches!(unix_type, 0 | 0o100000)
            && attributes & 0x410 == 0
            && header[30..32] == [0, 0]
            && std::str::from_utf8(name).is_ok()
            && local_header.is_some_and(|local| {
                local.starts_with(b"PK\x03\x04")
                    && local[6..28] == header[8..30]
                    && local[28..30] == [0, 0]
            })
            && local_name == Some(name);
    })
    .is_ok()
        && plain
}

fn visit_entry_headers(bytes: &[u8], mut visit: impl FnMut(&[u8], &[u8])) -> Result<()> {
    if bytes.len() < 22 {
        return Err(Error::Invalid("Zip file too short".into()));
    }
    let eocd_pos = (0..=bytes.len().saturating_sub(22))
        .rev()
        .find(|&index| bytes[index..].starts_with(&[0x50, 0x4b, 0x05, 0x06]))
        .ok_or_else(|| Error::Invalid("Invalid ZIP: EOCD not found".into()))?;
    let eocd = &bytes[eocd_pos..];
    if eocd.len() < 22 {
        return Err(Error::Invalid("Invalid ZIP EOCD record".into()));
    }
    let total_entries = u16::from_le_bytes([eocd[10], eocd[11]]) as usize;
    let cd_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as usize;
    if cd_offset >= bytes.len() {
        return Err(Error::Invalid(
            "Invalid ZIP central directory offset".into(),
        ));
    }

    let mut cursor = cd_offset;
    for _ in 0..total_entries {
        let header_end = cursor
            .checked_add(46)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| Error::Invalid("Invalid ZIP central directory".into()))?;
        if !bytes[cursor..header_end].starts_with(&[0x50, 0x4b, 0x01, 0x02]) {
            return Err(Error::Invalid("Invalid ZIP central directory entry".into()));
        }
        let name_len = u16::from_le_bytes([bytes[cursor + 28], bytes[cursor + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[cursor + 30], bytes[cursor + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[cursor + 32], bytes[cursor + 33]]) as usize;
        let name_start = header_end;
        let name_end = name_start
            .checked_add(name_len)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| Error::Invalid("Invalid ZIP entry name".into()))?;
        let next = name_end
            .checked_add(extra_len)
            .and_then(|end| end.checked_add(comment_len))
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| Error::Invalid("Invalid ZIP central directory bounds".into()))?;
        visit(&bytes[cursor..header_end], &bytes[name_start..name_end]);
        cursor = next;
    }
    Ok(())
}

pub fn unpack(bytes: &[u8]) -> Result<Vec<ZipEntry>> {
    unpack_selected(bytes, usize::MAX, usize::MAX, |_| true)
}

/// Unpacks only entries selected by `include`, with limits on decompressed data.
/// This is useful for container formats that include large unrelated assets.
pub fn unpack_selected<F>(
    bytes: &[u8],
    max_total_uncompressed: usize,
    max_entry_uncompressed: usize,
    mut include: F,
) -> Result<Vec<ZipEntry>>
where
    F: FnMut(&str) -> bool,
{
    if bytes.len() < 22 {
        return Err(Error::Invalid("Zip file too short".into()));
    }
    // Search for End of Central Directory signature: 0x06054b50 (PK\x05\x06)
    let mut eocd_pos = None;
    for i in (0..=bytes.len().saturating_sub(22)).rev() {
        if bytes[i..].starts_with(&[0x50, 0x4b, 0x05, 0x06]) {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd_offset =
        eocd_pos.ok_or_else(|| Error::Invalid("Invalid ZIP: EOCD not found".into()))?;
    let eocd = &bytes[eocd_offset..];
    if eocd.len() < 22 {
        return Err(Error::Invalid("Invalid ZIP EOCD record".into()));
    }
    let total_entries = u16::from_le_bytes([eocd[10], eocd[11]]) as usize;
    let cd_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as usize;

    if cd_offset >= bytes.len() {
        return Err(Error::Invalid(
            "Invalid ZIP central directory offset".into(),
        ));
    }

    let mut cursor = cd_offset;
    let mut entries = Vec::with_capacity(total_entries.min(1024));
    let mut total_uncompressed = 0usize;

    for _ in 0..total_entries {
        if cursor + 46 > bytes.len() {
            break;
        }
        if !bytes[cursor..].starts_with(&[0x50, 0x4b, 0x01, 0x02]) {
            break;
        }
        let method = u16::from_le_bytes([bytes[cursor + 10], bytes[cursor + 11]]);
        let comp_size = u32::from_le_bytes([
            bytes[cursor + 20],
            bytes[cursor + 21],
            bytes[cursor + 22],
            bytes[cursor + 23],
        ]) as usize;
        let uncomp_size = u32::from_le_bytes([
            bytes[cursor + 24],
            bytes[cursor + 25],
            bytes[cursor + 26],
            bytes[cursor + 27],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[cursor + 28], bytes[cursor + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[cursor + 30], bytes[cursor + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[cursor + 32], bytes[cursor + 33]]) as usize;
        let local_hdr_offset = u32::from_le_bytes([
            bytes[cursor + 42],
            bytes[cursor + 43],
            bytes[cursor + 44],
            bytes[cursor + 45],
        ]) as usize;

        let name_start = cursor + 46;
        let name_end = name_start + name_len;
        if name_end > bytes.len() {
            break;
        }
        let name = String::from_utf8_lossy(&bytes[name_start..name_end]).to_string();
        cursor = name_end + extra_len + comment_len;

        if !include(&name) {
            continue;
        }

        if uncomp_size > max_entry_uncompressed {
            return Err(Error::Invalid(format!(
                "ZIP entry exceeds {} MiB uncompressed limit",
                max_entry_uncompressed / (1024 * 1024)
            )));
        }
        total_uncompressed = total_uncompressed
            .checked_add(uncomp_size)
            .filter(|total| *total <= max_total_uncompressed)
            .ok_or_else(|| {
                Error::Invalid(format!(
                    "ZIP entries exceed {} MiB uncompressed limit",
                    max_total_uncompressed / (1024 * 1024)
                ))
            })?;

        // Skip directory entries
        if name.ends_with('/') {
            continue;
        }

        // Read local file header to locate raw data
        if local_hdr_offset + 30 > bytes.len() {
            continue;
        }
        let loc = &bytes[local_hdr_offset..];
        if !loc.starts_with(&[0x50, 0x4b, 0x03, 0x04]) {
            continue;
        }
        let loc_name_len = u16::from_le_bytes([loc[26], loc[27]]) as usize;
        let loc_extra_len = u16::from_le_bytes([loc[28], loc[29]]) as usize;
        let data_start = local_hdr_offset + 30 + loc_name_len + loc_extra_len;
        let data_end = data_start + comp_size;

        if data_end > bytes.len() {
            continue;
        }
        let raw_data = &bytes[data_start..data_end];

        let decompressed = match method {
            0 => raw_data.to_vec(),
            8 => {
                let decoder = DeflateDecoder::new(raw_data);
                let mut out = Vec::with_capacity(uncomp_size.min(10 * 1024 * 1024));
                let read_limit = (max_entry_uncompressed as u64).saturating_add(1);
                decoder
                    .take(read_limit)
                    .read_to_end(&mut out)
                    .map_err(|error| Error::Invalid(format!("Invalid ZIP entry: {error}")))?;
                if out.len() > max_entry_uncompressed {
                    return Err(Error::Invalid(format!(
                        "ZIP entry exceeds {} MiB uncompressed limit",
                        max_entry_uncompressed / (1024 * 1024)
                    )));
                }
                out
            }
            _ => continue,
        };

        if decompressed.len() > uncomp_size {
            return Err(Error::Invalid("Invalid ZIP entry size".into()));
        }

        entries.push(ZipEntry {
            path: name,
            data: decompressed,
        });
    }

    Ok(entries)
}

pub fn pack(entries: &[(&str, &[u8], bool)]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut cd_records = Vec::new();

    for &(path, data, compress) in entries {
        let local_offset = out.len() as u32;
        let path_bytes = path.as_bytes();
        let path_len = u16::try_from(path_bytes.len())
            .map_err(|_| Error::Invalid("ZIP entry name is too long".into()))?;
        let flags = if path.is_ascii() { 0_u16 } else { 1 << 11 };
        let uncompressed_size = data.len() as u32;

        let mut crc = Crc::new();
        crc.update(data);
        let crc_val = crc.sum();

        let (method, compressed_data) = if compress && !data.is_empty() {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
            encoder
                .write_all(data)
                .map_err(|e| Error::Invalid(e.to_string()))?;
            let res = encoder
                .finish()
                .map_err(|e| Error::Invalid(e.to_string()))?;
            (8_u16, res)
        } else {
            (0_u16, data.to_vec())
        };
        let compressed_size = compressed_data.len() as u32;

        // Write local file header
        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        out.extend_from_slice(&20_u16.to_le_bytes()); // version needed: 2.0
        out.extend_from_slice(&flags.to_le_bytes()); // general purpose flag
        out.extend_from_slice(&method.to_le_bytes()); // compression method
        out.extend_from_slice(&0_u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x2100_u16.to_le_bytes()); // mod date (standard non-zero date)
        out.extend_from_slice(&crc_val.to_le_bytes());
        out.extend_from_slice(&compressed_size.to_le_bytes());
        out.extend_from_slice(&uncompressed_size.to_le_bytes());
        out.extend_from_slice(&path_len.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes()); // extra field len
        out.extend_from_slice(path_bytes);
        out.extend_from_slice(&compressed_data);

        // Store CD header info
        let mut cd = Vec::new();
        cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        cd.extend_from_slice(&20_u16.to_le_bytes()); // version made by
        cd.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        cd.extend_from_slice(&flags.to_le_bytes()); // flag
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0_u16.to_le_bytes()); // mod time
        cd.extend_from_slice(&0x2100_u16.to_le_bytes()); // mod date
        cd.extend_from_slice(&crc_val.to_le_bytes());
        cd.extend_from_slice(&compressed_size.to_le_bytes());
        cd.extend_from_slice(&uncompressed_size.to_le_bytes());
        cd.extend_from_slice(&path_len.to_le_bytes());
        cd.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        cd.extend_from_slice(&0_u16.to_le_bytes()); // comment len
        cd.extend_from_slice(&0_u16.to_le_bytes()); // disk number
        cd.extend_from_slice(&0_u16.to_le_bytes()); // internal attrs
        cd.extend_from_slice(&0_u32.to_le_bytes()); // external attrs
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(path_bytes);
        cd_records.push(cd);
    }

    let cd_offset = out.len() as u32;
    let mut cd_size = 0_u32;
    for cd in &cd_records {
        out.extend_from_slice(cd);
        cd_size += cd.len() as u32;
    }

    // End of central directory record
    out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
    out.extend_from_slice(&0_u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0_u16.to_le_bytes()); // disk with cd
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes()); // total entries on disk
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes()); // total entries
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // comment length

    Ok(out)
}
