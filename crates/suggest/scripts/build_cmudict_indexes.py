#!/usr/bin/env python3
"""Build compact rhyme, homophone, and syllable indexes from CMUdict."""

import argparse
from collections import defaultdict
from pathlib import Path
import re
import zlib


VARIANT = re.compile(r"\(\d+\)$")
STRESS = re.compile(r"[012]$")
VOWEL = re.compile(r"^[A-Z]+[012]$")


def parse_rows(source: Path):
    pronunciations = defaultdict(set)
    for line in source.read_text(encoding="ascii").splitlines():
        if not line or line.startswith(";;; "):
            continue
        word, *phones = line.split()
        word = VARIANT.sub("", word).lower()
        if word.isascii() and word.isalpha() and phones:
            pronunciations[word].add(tuple(phones))
    return pronunciations


def common_words(directory: Path) -> set[str]:
    return {
        word.lower()
        for path in directory.glob("*.txt")
        for word in path.read_text(encoding="utf-8").splitlines()
    }


def preferred(words, common):
    return sorted(words, key=lambda word: (word not in common, len(word), word))


def write_groups(path: Path, groups, common) -> int:
    rows = [
        "\t".join(preferred(words, common))
        for _, words in sorted(groups.items())
        if len(words) > 1
    ]
    path.write_bytes(zlib.compress("\n".join(rows).encode("ascii"), 9))
    return len(rows)


def write_keyed_groups(path: Path, groups, common) -> int:
    rows = [
        f"{key}\t" + "\t".join(preferred(words, common))
        for key, words in sorted(groups.items())
        if len(words) > 1
    ]
    path.write_bytes(zlib.compress("\n".join(rows).encode("ascii"), 9))
    return len(rows)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("input", type=Path, help="pinned CMUdict cmudict.dict file")
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=Path("assets/cmudict"),
        help="directory for generated indexes",
    )
    parser.add_argument(
        "--common-words",
        type=Path,
        default=Path("assets/spelling/MobyWordsSingle"),
        help="Moby single-word shards used to rank familiar results",
    )
    args = parser.parse_args()

    words = parse_rows(args.input)
    common = common_words(args.common_words)
    rhymes = defaultdict(set)
    homophones = defaultdict(set)
    alliteration = defaultdict(set)
    near_rhymes = defaultdict(set)
    syllables = {}

    for word, variants in words.items():
        counts = set()
        for phones in variants:
            alliteration[phones[0]].add(word)
            vowel_indexes = [i for i, phone in enumerate(phones) if VOWEL.fullmatch(phone)]
            counts.add(len(vowel_indexes))
            if vowel_indexes:
                last_vowel = vowel_indexes[-1]
                coda = tuple(STRESS.sub("", phone) for phone in phones[last_vowel + 1 :])
                if coda:
                    near_rhymes[(len(vowel_indexes), coda)].add(word)
            stressed = next(
                (i for i in vowel_indexes if phones[i].endswith("1")),
                next((i for i in vowel_indexes if phones[i].endswith("2")), None),
            )
            if stressed is not None:
                key = " ".join(STRESS.sub("", phone) for phone in phones[stressed:])
                rhymes[key].add(word)
            homophone_key = " ".join(STRESS.sub("", phone) for phone in phones)
            homophones[homophone_key].add(word)
        if counts and min(counts) > 0:
            syllables[word] = sorted(counts)

    args.output_dir.mkdir(parents=True, exist_ok=True)
    rhyme_groups = write_groups(args.output_dir / "rhymes.zlib", rhymes, common)
    homophone_groups = write_groups(args.output_dir / "homophones.zlib", homophones, common)
    alliteration_groups = write_keyed_groups(
        args.output_dir / "alliteration.zlib", alliteration, common
    )
    near_rhyme_rows = [
        f"{syllables}|{' '.join(coda)}\t" + "\t".join(preferred(group, common))
        for (syllables, coda), group in sorted(near_rhymes.items())
        if len(group) > 1
    ]
    (args.output_dir / "near-rhymes.zlib").write_bytes(
        zlib.compress("\n".join(near_rhyme_rows).encode("ascii"), 9)
    )
    syllable_rows = [
        f"{word}\t{','.join(map(str, counts))}"
        for word, counts in sorted(syllables.items())
    ]
    (args.output_dir / "syllables.zlib").write_bytes(
        zlib.compress("\n".join(syllable_rows).encode("ascii"), 9)
    )
    print(
        f"{len(words):,} words, {rhyme_groups:,} rhyme groups, "
        f"{homophone_groups:,} homophone groups, {alliteration_groups:,} "
        f"alliteration groups, {len(near_rhyme_rows):,} near-rhyme groups, "
        f"{len(syllables):,} syllable entries"
    )


if __name__ == "__main__":
    main()
