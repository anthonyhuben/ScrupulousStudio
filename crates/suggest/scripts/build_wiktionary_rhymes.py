#!/usr/bin/env python3
"""Derive rhyme groups from the bundled English Wiktionary IPA records."""

from collections import defaultdict
import json
from pathlib import Path
import re
import unicodedata
import zlib

from dictionary_shard import BUCKETS, brotli, read_blocks

ROOT = Path(__file__).resolve().parents[1] / "assets"
VOWELS = frozenset("aeiouyæɑɒɔəɛɜɞɐɘɤɨɪɵʊʌʉɯœøɶɝɚɿʅɷ")


def rhyme_keys(pronunciation: str) -> set[str]:
    keys = set()
    for ipa in re.findall(r"/([^/]+)/", pronunciation):
        if not ipa or any(c.isspace() for c in ipa):
            continue
        # Treat explicitly optional sounds as pronunciation variants.
        variants = (re.sub(r"\(([^()]*)\)", r"\1", ipa), re.sub(r"\([^()]*\)", "", ipa))
        for variant in variants:
            ipa_text = unicodedata.normalize("NFD", variant)
            stress = "ˈ" if "ˈ" in ipa_text else "ˌ"
            ipa_text = ipa_text.rsplit(stress, 1)[-1]
            ipa_text = (
                ipa_text.replace("ɚ", "əɹ").replace("ɝ", "ɜɹ")
                .replace("ɡ", "g").replace("ɫ", "l").replace("ɻ", "ɹ")
            )
            sounds = "".join(c for c in ipa_text if c not in ".ˈˌːˑ͜͡")
            if any(not (c.isalpha() or unicodedata.category(c) == "Mn") for c in sounds):
                continue
            start = next((i for i, sound in enumerate(sounds) if sound in VOWELS), None)
            if start is not None:
                keys.add(sounds[start:])
    return keys


def main() -> None:
    wiktionary = ROOT / "wiktionary"
    common = {
        line.lower()
        for path in (ROOT / "spelling" / "MobyWordsSingle").glob("*.txt")
        for line in path.read_text(encoding="utf-8").splitlines()
    }
    groups = defaultdict(set)
    for bucket in BUCKETS:
        shard = (wiktionary / "english" / f"{bucket}.dict").read_bytes()
        for _, _, records in read_blocks(shard):
            for line in brotli(records, decompress=True).splitlines():
                entry = json.loads(line)
                word = entry[""]
                if word.isalpha() and entry.get("i"):
                    for key in rhyme_keys(entry["i"]):
                        groups[key].add(word.lower())

    lines = [
        "\t".join(sorted(group, key=lambda word: (word not in common, len(word), word)))
        for _, group in sorted(groups.items())
        if len(group) > 1
    ]
    output = wiktionary / "rhymes.zlib"
    output.write_bytes(zlib.compress("\n".join(lines).encode("utf-8"), 9))
    print(f"{len(lines):,} rhyme groups, {output.stat().st_size:,} compressed bytes")


if __name__ == "__main__":
    main()
