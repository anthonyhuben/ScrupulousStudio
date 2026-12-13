use serde::de::DeserializeOwned;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

const MAGIC: &[u8] = b"SDICT1\n";
const SHARD_COUNT: usize = 27;
const MAX_CACHED_BYTES: usize = 4 * 1024 * 1024;

macro_rules! dictionary_shards {
    ($folder:literal) => {
        dictionary_shards!($folder, [
            a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t, u, v, w, x, y, z, other
        ])
    };
    ($folder:literal, [$($bucket:ident),*]) => {
        $crate::dictionary_shard::Dictionary::new([$(
            include_bytes!(concat!("../assets/", $folder, "/", stringify!($bucket), ".dict"))
        ),*])
    };
}
pub(crate) use dictionary_shards;

pub(crate) struct Dictionary {
    shards: [&'static [u8]; SHARD_COUNT],
}

impl Dictionary {
    pub(crate) const fn new(shards: [&'static [u8]; SHARD_COUNT]) -> Self {
        Self { shards }
    }

    fn shard(&self, word: &str) -> Option<Shard> {
        // Match the packer's first-character lowercase mapping, including
        // characters whose lowercase form expands to multiple code points.
        let mut initial = word.chars().next()?.to_lowercase();
        let bucket = match (initial.next()?, initial.next()) {
            (letter @ 'a'..='z', None) => (letter as u8 - b'a') as usize,
            _ => SHARD_COUNT - 1,
        };
        Shard::new(self.shards.get(bucket)?)
    }

    pub(crate) fn lookup<T: DeserializeOwned>(&self, query: &str, limit: usize) -> Option<Vec<T>> {
        let key = query.to_lowercase();
        let shard = self.shard(query)?;
        let block = shard.block(shard.search(&key)?)?;
        let headwords = decode(block.headwords, '\0')?;
        let first = headwords.lower_bound(&key)?;
        let count = headwords
            .records(first, '\0')?
            .take(limit)
            .take_while(|word| word.to_lowercase() == key)
            .count();
        if count == 0 {
            return None;
        }
        let definitions = decode(block.definitions, '\n')?;
        Some(
            definitions
                .records(first, '\n')?
                .take(count)
                .filter_map(|record| serde_json::from_str(record).ok())
                .collect(),
        )
    }

    pub(crate) fn suggest(&self, raw_prefix: &str, max: usize) -> Vec<String> {
        let prefix = raw_prefix.to_lowercase();
        let Some(shard) = self.shard(raw_prefix) else {
            return Vec::new();
        };
        let Some(start) = shard.search(&prefix) else {
            return Vec::new();
        };
        let mut suggestions = Vec::new();
        let mut previous = String::new();
        for index in start..shard.block_count {
            let Some(block) = shard.block(index) else {
                break;
            };
            if index > start && !block.first_key.starts_with(&prefix) {
                break;
            }
            let Some(headwords) = decode(block.headwords, '\0') else {
                break;
            };
            let Some(first) = headwords.lower_bound(&prefix) else {
                break;
            };
            let Some(words) = headwords.records(first, '\0') else {
                break;
            };
            for word in words {
                let key = word.to_lowercase();
                if !key.starts_with(&prefix) {
                    return suggestions;
                }
                if key != previous {
                    suggestions.push(word.to_owned());
                    previous = key;
                    if suggestions.len() == max {
                        return suggestions;
                    }
                }
            }
        }
        suggestions
    }
}

struct Shard {
    directory: &'static [u8],
    data: &'static [u8],
    block_count: usize,
}

impl Shard {
    fn new(bytes: &'static [u8]) -> Option<Self> {
        let bytes = bytes.strip_prefix(MAGIC)?;
        let block_count = read_u32(bytes, 0)?;
        let (directory, data) = bytes
            .get(4..)?
            .split_at_checked(block_count.checked_add(1)?.checked_mul(4)?)?;
        Some(Self {
            directory,
            data,
            block_count,
        })
    }

    fn block(&self, index: usize) -> Option<Block> {
        let offset = index.checked_mul(4)?;
        let start = read_u32(self.directory, offset)?;
        let end = read_u32(self.directory, offset.checked_add(4)?)?;
        let block = self.data.get(start..end)?;
        let key_len = read_u32(block, 0)?;
        let heads_len = read_u32(block, 4)?;
        let (key, frames) = block.get(8..)?.split_at_checked(key_len)?;
        let (headwords, definitions) = frames.split_at_checked(heads_len)?;
        Some(Block {
            first_key: std::str::from_utf8(key).ok()?,
            headwords,
            definitions,
        })
    }

    // Case variants share a block. Search for the last block whose first key
    // is at or before the query, or start at block zero for an earlier prefix.
    fn search(&self, key: &str) -> Option<usize> {
        if self.block_count == 0 {
            return None;
        }
        let mut low = 0;
        let mut high = self.block_count;
        while low < high {
            let mid = low + (high - low) / 2;
            if self.block(mid)?.first_key <= key {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        Some(low.saturating_sub(1))
    }
}

struct Block {
    first_key: &'static str,
    headwords: &'static [u8],
    definitions: &'static [u8],
}

struct DecodedFrame {
    text: String,
    offsets: Vec<usize>,
}

impl DecodedFrame {
    fn records(&self, first: usize, separator: char) -> Option<impl Iterator<Item = &str>> {
        let start = *self.offsets.get(first)?;
        Some(self.text.get(start..)?.split_terminator(separator))
    }

    fn lower_bound(&self, query: &str) -> Option<usize> {
        let mut low = 0;
        let mut high = self.offsets.len().saturating_sub(1);
        while low < high {
            let mid = low + (high - low) / 2;
            let start = *self.offsets.get(mid)?;
            let end = self.offsets.get(mid + 1)?.checked_sub(1)?;
            if self.text.get(start..end)?.to_lowercase().as_str() < query {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        Some(low)
    }

    fn size(&self) -> usize {
        self.text.capacity() + self.offsets.capacity() * std::mem::size_of::<usize>()
    }
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<usize> {
    let value = bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(value) as usize)
}

#[derive(Default)]
struct FrameCache {
    entries: VecDeque<(&'static [u8], Arc<DecodedFrame>)>,
    bytes: usize,
}

fn decode(frame: &'static [u8], separator: char) -> Option<Arc<DecodedFrame>> {
    static CACHE: OnceLock<Mutex<FrameCache>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Mutex::default).lock().ok()?;
    if let Some(position) = cache
        .entries
        .iter()
        .position(|(cached, _)| std::ptr::eq(*cached, frame))
    {
        let entry = cache.entries.remove(position)?;
        let decoded = Arc::clone(&entry.1);
        cache.entries.push_back(entry);
        return Some(decoded);
    }

    let mut bytes = Vec::new();
    let mut compressed = frame;
    brotli_decompressor::BrotliDecompress(&mut compressed, &mut bytes).ok()?;
    let mut text = String::from_utf8(bytes).ok()?;
    text.shrink_to_fit();
    let offsets = std::iter::once(0)
        .chain(text.match_indices(separator).map(|(offset, _)| offset + 1))
        .collect();
    let decoded = Arc::new(DecodedFrame { text, offsets });
    let size = decoded.size();
    if size <= MAX_CACHED_BYTES {
        while cache.bytes + size > MAX_CACHED_BYTES {
            let (_, oldest) = cache.entries.pop_front()?;
            cache.bytes -= oldest.size();
        }
        cache.bytes += size;
        cache.entries.push_back((frame, Arc::clone(&decoded)));
    }
    Some(decoded)
}
