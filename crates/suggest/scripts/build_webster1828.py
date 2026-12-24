#!/usr/bin/env python3
"""Build Webster 1828 lookup shards and word lists from the source CSV."""

import argparse
import csv
import hashlib
import json
import re
from html.parser import HTMLParser
from pathlib import Path

from dictionary_shard import BUCKETS, LETTERS, pack_shard

ROOT = Path(__file__).resolve().parents[1] / "assets" / "webster1828"
SOURCE_SHA256 = "5ba9750ae13e3938441721d00677f8eacf45b63bd631639de247155892e54fb0"


class DefinitionText(HTMLParser):
    """Keep paragraph boundaries and decode HTML entities for offline display."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.parts = []

    def handle_starttag(self, tag, attrs):
        if tag in {"p", "br", "div", "li"}:
            self.parts.append("\n\n")

    def handle_endtag(self, tag):
        if tag in {"p", "div", "li"}:
            self.parts.append("\n\n")

    def handle_data(self, data):
        self.parts.append(data)

    def text(self):
        return "\n\n".join(
            cleaned for part in re.split(r"\n\s*\n", "".join(self.parts))
            if (cleaned := " ".join(part.split()))
        )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path, help="downloaded webster1828.csv")
    source = parser.parse_args().source
    if hashlib.sha256(source.read_bytes()).hexdigest() != SOURCE_SHA256:
        raise SystemExit("Unexpected Webster 1828 source checksum")

    entries = {}
    with source.open(encoding="utf-8", newline="") as stream:
        for row in csv.reader(stream):
            if len(row) != 2 or not row[0].strip():
                raise SystemExit(f"Invalid CSV row: {row[:1]!r}")
            word, html = row
            parser = DefinitionText()
            parser.feed(html)
            parser.close()
            definition = parser.text()
            if not definition:
                raise SystemExit(f"Empty definition for {word!r}")
            key = word.lower()
            if key not in entries:
                entries[key] = {"word": word, "entries": []}
            if definition not in entries[key]["entries"]:
                entries[key]["entries"].append(definition)

    rows = {bucket: [] for bucket in BUCKETS}
    for key, entry in sorted(entries.items()):
        bucket = key[0] if key[0] in LETTERS else "other"
        record = json.dumps(entry, ensure_ascii=False, separators=(",", ":"))
        rows[bucket].append((key, record.encode("utf-8")))

    words = ROOT / "words"
    words.mkdir(exist_ok=True)
    for bucket, records in rows.items():
        (ROOT / f"{bucket}.dict").write_bytes(pack_shard(records, "word"))
        (words / f"{bucket}.txt").write_text(
            "".join(f"{key}\n" for key, _ in records), encoding="utf-8"
        )
    print(f"Built {len(entries):,} headwords in {len(rows)} shards")


if __name__ == "__main__":
    main()
