#!/usr/bin/env python3
"""Convert the StarDict web1913 data into sorted, compressed lookup shards."""

import argparse
import gzip
import json
import re
import struct
import unicodedata
from pathlib import Path

from dictionary_shard import BUCKETS, LETTERS, pack_shard

ACCENT_MARKS = {
    "\"": "\u0308",  # diaeresis
    "'": "\u0301",  # acute
    "`": "\u0300",  # grave
    "^": "\u0302",  # circumflex
    "=": "\u0304",  # macron
    "~": "\u0303",  # tilde
    ".": "\u0307",  # dot above
    "-": "\u0306",  # breve
}

SPECIAL_CHARACTERS = {
    "ae": "æ",
    "AE": "Æ",
    "oe": "œ",
    "OE": "Œ",
    "eth": "ð",
    "edh": "ð",
    "thorn": "þ",
    "yogh": "ȝ",
    "add": "a\u0324",
    "ntil": "ñ",
    "Ntil": "Ñ",
    "deg": "°",
    "dag": "†",
    "ddag": "‡",
    "sect": "§",
    "para": "¶",
    "pounds": "£",
    "times": "×",
    "divide": "÷",
    "frac12": "½",
    "frac13": "⅓",
    "frac14": "¼",
    "frac23": "⅔",
    "sharp": "♯",
    "flat": "♭",
    "root": "√",
    "hand": "☞",
    "middot": "•",
    "natural": "♮",
    "bar": "|",
    "cuberoot": "∛",
    "nabla": "∇",
    "schwa": "ə",
    "nsm": "n\u0331",
    "aemac": "ǣ",
    "oomac": "ōō",
    "oemac": "ōē",
    "sec": "˝",
    "bprime": "´",
    "prime": "´",
    "ldquo": "“",
    "rdquo": "”",
    "lsquo": "‘",
    "rsquo": "’",
}

GREEK_LETTERS = {
    "alpha": "α",
    "beta": "β",
    "gamma": "γ",
    "delta": "δ",
    "epsilon": "ε",
    "zeta": "ζ",
    "eta": "η",
    "theta": "θ",
    "iota": "ι",
    "kappa": "κ",
    "lambda": "λ",
    "mu": "μ",
    "nu": "ν",
    "xi": "ξ",
    "omicron": "ο",
    "pi": "π",
    "rho": "ρ",
    "sigma": "σ",
    "tau": "τ",
    "upsilon": "υ",
    "phi": "φ",
    "chi": "χ",
    "psi": "ψ",
    "omega": "ω",
}

BRACKET_TOKEN = re.compile(r"\[([^\[\]\n]{1,16})\]")
PRONUNCIATION = re.compile(r"\\([^\\\n]+)\\")
DIACRITIC_TOKEN = re.compile(r"^([=^~.\-'`\"]?)([A-Za-z]{1,2})([=^~.\-'`\"]?)$")
PRONUNCIATION_RESPELLING = re.compile(r"(/[^/\n]+/)(\s*)\(([^()\n]*)\)")


def decode_bracket_token(token: str) -> str:
    """Decode common Webster ASCII-font codes without changing editorial labels."""
    if token in SPECIAL_CHARACTERS:
        return SPECIAL_CHARACTERS[token]
    if token.lower() in GREEK_LETTERS:
        letter = GREEK_LETTERS[token.lower()]
        return letter.upper() if token.isupper() else letter

    # GCIDE/Webster uses both named suffixes and punctuation marks for
    # pronunciation characters, e.g. [imac], [a^], [^e], and ["o].
    named_suffixes = {
        "um": "\u0308",
        "mac": "\u0304",
        "sl": "\u0304",
        "cir": "\u0302",
        "cr": "\u0306",
        "til": "\u0303",
        "dot": "\u0307",
        "grave": "\u0300",
        "acute": "\u0301",
    }
    for suffix, combining_mark in named_suffixes.items():
        if token.lower().endswith(suffix):
            letters = token[: -len(suffix)]
            if letters and all(char.lower() in "aeiouy" for char in letters):
                return unicodedata.normalize(
                    "NFC", letters + combining_mark
                )

    match = DIACRITIC_TOKEN.fullmatch(token)
    if match:
        prefix, letters, suffix = match.groups()
        mark = ACCENT_MARKS.get(prefix) or ACCENT_MARKS.get(suffix)
        if mark and all(char.lower() in "aeiouy" for char in letters):
            return unicodedata.normalize("NFC", letters + mark)

    # Keep editorial notes such as [Obs.] intact; unknown codes are left
    # visible for later correction instead of being silently discarded.
    return f"[{token}]"


def format_webster_text(text: str) -> str:
    text = BRACKET_TOKEN.sub(lambda match: decode_bracket_token(match.group(1)), text)

    def format_pronunciation(match: re.Match[str]) -> str:
        pronunciation = match.group(1)
        pronunciation = pronunciation.replace("*", "-")
        pronunciation = pronunciation.replace('"', "´").replace("`", "ˋ")
        return f"/{pronunciation}/"

    text = PRONUNCIATION.sub(format_pronunciation, text)
    text = text.replace("``", "“").replace("''", "”")
    text = text.replace('"', "´").replace("`", "ˋ")

    def format_respelling(match: re.Match[str]) -> str:
        respelling = match.group(3).replace("*", "-")
        return f"{match.group(1)}{match.group(2)}({respelling})"

    text = PRONUNCIATION_RESPELLING.sub(format_respelling, text)
    text = text.replace("--", "—")

    # StarDict carries Gutenberg's fixed-width line wraps. Reflow each
    # paragraph so they do not appear as arbitrary breaks in the app. Keep
    # numbered senses and labeled sections as their own readable paragraphs.
    source_paragraphs = []
    current_lines = []
    for line in text.splitlines():
        if not line.strip():
            if current_lines:
                source_paragraphs.append(current_lines)
                current_lines = []
            continue
        if current_lines and not line[0].isspace():
            source_paragraphs.append(current_lines)
            current_lines = []
        current_lines.append(line)
    if current_lines:
        source_paragraphs.append(current_lines)

    paragraphs = []
    for source_lines in source_paragraphs:
        lines = [line.strip() for line in source_lines if line.strip()]
        groups = []
        current = []
        for line in lines:
            starts_section = bool(
                re.match(r"^(?:\d+\.|Syn:|Usage:|Note:|Obs:|Cf:|Syn\.)\s", line)
            )
            if starts_section and current:
                groups.append(" ".join(current))
                current = []
            current.append(line)
        if current:
            groups.append(" ".join(current))
        paragraphs.extend(groups)
    return "\n\n".join(paragraph for paragraph in paragraphs if paragraph)


def bucket_for(word: str) -> str:
    first = word[:1].lower()
    return first if first in LETTERS else "other"


def read_stardict(source_dir: Path) -> dict[str, tuple[str, list[str]]]:
    index_files = list(source_dir.glob("*web1913.idx"))
    data_files = list(source_dir.glob("*web1913.dict.dz"))
    if len(index_files) != 1 or len(data_files) != 1:
        raise SystemExit("source directory must contain one *web1913.idx and one *web1913.dict.dz")

    index = index_files[0].read_bytes()
    data = gzip.decompress(data_files[0].read_bytes())
    entries: dict[str, tuple[str, list[str]]] = {}
    cursor = 0
    while cursor < len(index):
        try:
            word_end = index.index(0, cursor)
        except ValueError as error:
            raise SystemExit(f"invalid StarDict index at byte {cursor}: missing word terminator") from error
        word = index[cursor:word_end].decode("utf-8")
        record = index[word_end + 1 : word_end + 9]
        if len(record) != 8:
            raise SystemExit(f"invalid StarDict index record for {word!r}")
        offset, size = struct.unpack(">II", record)
        raw_entry = data[offset : offset + size]
        if len(raw_entry) != size:
            raise SystemExit(f"invalid StarDict data range for {word!r}")
        text = raw_entry.decode("utf-8", errors="replace")
        text = format_webster_text(text.replace("\r\n", "\n")).strip()
        key = word.lower()
        if text:
            if key in entries:
                display_word, definitions = entries[key]
                if text not in definitions:
                    definitions.append(text)
            else:
                entries[key] = (word, [text])
        cursor = word_end + 9

    return entries


def write_shards(entries: dict[str, tuple[str, list[str]]], output_dir: Path) -> None:
    rows: dict[str, list[tuple[str, bytes]]] = {bucket: [] for bucket in BUCKETS}
    for key, (word, definitions) in entries.items():
        line = json.dumps(
            {"word": word, "entries": definitions},
            ensure_ascii=False,
            separators=(",", ":"),
        ).encode("utf-8")
        rows[bucket_for(key)].append((key, line))

    output_dir.mkdir(parents=True, exist_ok=True)
    for bucket, bucket_rows in rows.items():
        bucket_rows.sort(key=lambda row: (row[0], row[1]))
        packed = pack_shard(bucket_rows, "word")
        (output_dir / f"{bucket}.dict").write_bytes(packed)
        print(
            f"{bucket:>5}: {len(bucket_rows):>8,} entries, "
            f"{len(packed) / (1024 * 1024):>6.1f} MiB bundled"
        )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("source_dir", type=Path, help="extracted StarDict web1913 directory")
    parser.add_argument(
        "--output",
        type=Path,
        default=Path("assets/webster1913"),
        help="directory for generated shards",
    )
    args = parser.parse_args()
    entries = read_stardict(args.source_dir)
    print(f"Loaded {sum(len(defs) for _, defs in entries.values()):,} entry texts")
    write_shards(entries, args.output)


if __name__ == "__main__":
    main()
