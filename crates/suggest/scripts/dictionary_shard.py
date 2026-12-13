"""Read and write the dictionary container used by Suggest."""

import json
import struct
import subprocess


LETTERS = "abcdefghijklmnopqrstuvwxyz"
BUCKETS = (*LETTERS, "other")
MAGIC = b"SDICT1\n"
BLOCK_TARGET = 512 * 1024


def brotli(data: bytes, *, decompress: bool = False) -> bytes:
    flags = ["-d"] if decompress else ["-q", "9"]
    return subprocess.run(
        ["brotli", *flags, "-c"], input=data, stdout=subprocess.PIPE, check=True
    ).stdout


def pack_block(key: str, words: bytearray, records: bytearray) -> bytes:
    first_key = key.encode("utf-8")
    headwords = brotli(words)
    return (
        struct.pack("<II", len(first_key), len(headwords))
        + first_key
        + headwords
        + brotli(records)
    )


def pack_shard(rows: list[tuple[str, bytes]], word_field: str) -> bytes:
    blocks = []
    first_key = previous_key = ""
    words = bytearray()
    records = bytearray()
    for key, row in rows:
        if len(records) >= BLOCK_TARGET and key != previous_key:
            blocks.append(pack_block(first_key, words, records))
            records.clear()
            words.clear()
        if not records:
            first_key = key
        word = json.loads(row)[word_field]
        if not word or "\x00" in word or word.lower() != key:
            raise ValueError(f"invalid dictionary headword {word!r} for key {key!r}")
        words.extend(word.encode("utf-8"))
        words.append(0)
        records.extend(row)
        records.append(ord("\n"))
        previous_key = key
    if records:
        blocks.append(pack_block(first_key, words, records))

    # Directory offsets are relative to the start of the block data. The final
    # offset marks the end of the last block, including for an empty shard.
    offsets = [0]
    for block in blocks:
        offsets.append(offsets[-1] + len(block))
    return (
        MAGIC
        + struct.pack("<I", len(blocks))
        + struct.pack(f"<{len(offsets)}I", *offsets)
        + b"".join(blocks)
    )


def read_blocks(shard: bytes):
    if not shard.startswith(MAGIC):
        raise ValueError("invalid dictionary shard header")
    count = struct.unpack_from("<I", shard, len(MAGIC))[0]
    offsets = struct.unpack_from(f"<{count + 1}I", shard, len(MAGIC) + 4)
    start = len(MAGIC) + 4 + 4 * len(offsets)
    if offsets[0] != 0 or start + offsets[-1] != len(shard):
        raise ValueError("invalid dictionary block offsets")
    for begin, end in zip(offsets, offsets[1:]):
        block = shard[start + begin : start + end]
        key_len, heads_len = struct.unpack_from("<II", block)
        heads_start = 8 + key_len
        defs_start = heads_start + heads_len
        if defs_start >= len(block):
            raise ValueError("invalid dictionary block lengths")
        yield (
            block[8:heads_start].decode("utf-8"),
            block[heads_start:defs_start],
            block[defs_start:],
        )
