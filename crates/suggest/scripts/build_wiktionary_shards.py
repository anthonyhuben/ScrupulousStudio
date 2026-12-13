#!/usr/bin/env python3
"""Split the compact English Wiktionary JSONL file into lookup shards."""

import argparse
import json
from pathlib import Path

from dictionary_shard import BUCKETS, LETTERS, pack_shard


def bucket_for(word: str) -> str:
    first = word[:1].lower()
    return first if first in LETTERS else "other"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("input", type=Path, help="compact dictionary-en.json JSONL file")
    parser.add_argument(
        "--output",
        type=Path,
        default=Path("assets/wiktionary/english"),
        help="directory for generated shards",
    )
    args = parser.parse_args()

    rows: dict[str, list[tuple[str, bytes]]] = {bucket: [] for bucket in BUCKETS}
    with args.input.open("rb") as source:
        for line_number, raw_line in enumerate(source, start=1):
            line = raw_line.rstrip(b"\r\n")
            if not line:
                continue
            try:
                item = json.loads(line)
                word = item[""]
            except (json.JSONDecodeError, KeyError, TypeError) as error:
                raise SystemExit(f"invalid compact dictionary row {line_number}: {error}")
            if not isinstance(word, str) or not word:
                raise SystemExit(f"missing word in compact dictionary row {line_number}")
            rows[bucket_for(word)].append((word.lower(), line))

    args.output.mkdir(parents=True, exist_ok=True)
    for bucket, bucket_rows in rows.items():
        bucket_rows.sort(key=lambda row: (row[0], row[1]))
        packed = pack_shard(bucket_rows, "")
        (args.output / f"{bucket}.dict").write_bytes(packed)
        print(
            f"{bucket:>5}: {len(bucket_rows):>8,} words, "
            f"{len(packed) / (1024 * 1024):>6.1f} MiB bundled"
        )


if __name__ == "__main__":
    main()
