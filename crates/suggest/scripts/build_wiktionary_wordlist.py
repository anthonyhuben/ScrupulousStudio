#!/usr/bin/env python3
"""Build WiktionaryWords shards from the bundled compact English dictionary."""

import argparse
from pathlib import Path

from dictionary_shard import BUCKETS, LETTERS, brotli, read_blocks

ROOT = Path(__file__).resolve().parents[1]


def bucket_for(word: str) -> str:
    first = word[:1].lower()
    return first if first in LETTERS else "other"


def existing_spellings(spelling_root: Path, output: Path) -> set[str]:
    spellings: set[str] = set()
    for folder in spelling_root.iterdir():
        if (
            not folder.is_dir()
            or folder.name == "WiktionaryWords"
            or folder.resolve() == output.resolve()
        ):
            continue
        for path in folder.glob("*.txt"):
            for line in path.read_text(encoding="utf-8").splitlines():
                word = line.strip()
                if word and not word.startswith("#"):
                    spellings.add(word.lower())
    return spellings


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--input",
        type=Path,
        default=ROOT / "assets/wiktionary/english",
        help="directory containing the bundled *.dict shards",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=ROOT / "assets/spelling/WiktionaryWords",
        help="directory for generated first-character text shards",
    )
    args = parser.parse_args()

    spelling_root = ROOT / "assets/spelling"
    excluded = existing_spellings(spelling_root, args.output)
    words: dict[str, set[str]] = {bucket: set() for bucket in BUCKETS}
    overlapping: set[str] = set()
    entry_count = 0
    for bucket in BUCKETS:
        path = args.input / f"{bucket}.dict"
        for _, headwords, _ in read_blocks(path.read_bytes()):
            text = brotli(headwords, decompress=True).decode("utf-8")
            if not text.endswith("\0"):
                raise SystemExit(f"unterminated Wiktionary list in {path}")
            for word in text[:-1].split("\0"):
                if not word or any(c in word for c in "\r\n"):
                    raise SystemExit(f"invalid Wiktionary headword in {path}")
                entry_count += 1
                normalized = word.lower()
                if normalized in excluded:
                    overlapping.add(normalized)
                else:
                    words[bucket_for(normalized)].add(normalized)

    args.output.mkdir(parents=True, exist_ok=True)
    total = 0
    for bucket, bucket_words in words.items():
        sorted_words = sorted(bucket_words)
        filename = "Other" if bucket == "other" else bucket.upper()
        (args.output / f"WiktionaryWords_{filename}.txt").write_text(
            "".join(f"{word}\n" for word in sorted_words), encoding="utf-8"
        )
        total += len(sorted_words)
        print(f"{filename:>5}: {len(sorted_words):>8,} words")

    print(
        f"Generated {total:,} unique spellings from {entry_count:,} entries; "
        f"excluded {len(overlapping):,} spellings already in other lists."
    )


if __name__ == "__main__":
    main()
