#!/usr/bin/env python3
"""Generate alphabetized Fallows lists from an external Gutenberg text file."""

import argparse
import hashlib
import json
import re
import string
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "assets" / "fallows1898"
SOURCE_SHA256 = "984027cf3c918c1bb1ebed47248ba58373fa8efdac78cef33eb886a26b920f0a"
REFERENCE = re.compile(r"\[\s*see\s*([^\]]+)\]", re.I)
HEADWORD = re.compile(r"^([A-Za-z]+(?:['’\-][A-Za-z]+)*(?: [A-Za-z]+(?:['’\-][A-Za-z]+)*)*)")


def clean_terms(text):
    text = REFERENCE.sub("", text)
    text = re.sub(r"\{[^}]*\}|\[[^\]]*\]", "", text)
    terms = []
    for part in re.split(r"[,;]", text):
        part = " ".join(part.split()).split(":", 1)[0].strip(" .\\\"'’")
        if not 1 <= len(part) <= 60 or len(part.split()) > 6:
            continue
        if not re.fullmatch(r"[A-Za-z]+(?:[ '’\-][A-Za-z]+)*", part):
            continue
        term = part.lower().replace("’", "'")
        if term not in terms:
            terms.append(term)
    return terms


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path, help="downloaded Gutenberg pg51155.txt")
    source = parser.parse_args().source.read_bytes()
    if hashlib.sha256(source).hexdigest() != SOURCE_SHA256:
        raise SystemExit("Unexpected Gutenberg source checksum")
    text = source.decode("utf-8").replace("\r\n", "\n")
    text = text.split("KEY: Aback.", 1)[1].split("*** END OF THE PROJECT GUTENBERG", 1)[0]
    text = "KEY: Aback." + text
    entries = {}
    skipped = 0
    for block in re.split(r"^=\s*$", text, flags=re.M):
        block = block.strip()
        if not block:
            continue
        header = re.match(r"^(?:KEY|KET):[ \t]*(.*)", block)
        match = HEADWORD.match(header[1]) if header else None
        if not match or match[1].upper() in {"SYN", "ANT"}:
            skipped += 1
            continue
        word = match[1].lower().replace("’", "'")
        sections = re.split(r"^(SYN|ANT):[ \t]*", block, flags=re.M)
        pos_match = re.search(r"\\\s*(n|v|a|adj|adv|prep)\s*\.\s*\\", sections[0], re.I)
        pos = pos_match[1].lower() if pos_match else None
        sense = {"part_of_speech": pos, "synonyms": [], "antonyms": [], "references": []}
        for label, content in zip(sections[1::2], sections[2::2]):
            field = "synonyms" if label == "SYN" else "antonyms"
            for term in clean_terms(content):
                if term != word and term not in sense[field]:
                    sense[field].append(term)
        for ref in REFERENCE.findall(block):
            for target in re.split(r",|\band\b", ref, flags=re.I):
                for term in clean_terms(target):
                    if term != word and term not in sense["references"]:
                        sense["references"].append(term)
        if not any(sense[field] for field in ("synonyms", "antonyms", "references")):
            skipped += 1
            continue
        entry = entries.setdefault(word, {"word": word, "senses": []})
        if sense not in entry["senses"]:
            entry["senses"].append(sense)

    index_dir = ROOT / "index"
    word_dir = ROOT / "words"
    index_dir.mkdir(parents=True, exist_ok=True)
    word_dir.mkdir(parents=True, exist_ok=True)
    for letter in string.ascii_lowercase + "_":
        name = letter if letter != "_" else "other"
        shard = {
            word: entry for word, entry in sorted(entries.items())
            if (word[0] if word[0] in string.ascii_lowercase else "_") == letter
        }
        data = json.dumps(shard, ensure_ascii=False, separators=(",", ":")).encode()
        (index_dir / f"{name}.zlib").write_bytes(zlib.compress(data, 9))
        (word_dir / f"{name}.txt").write_text(
            "".join(f"{word}\n" for word in shard), encoding="utf-8"
        )
    print(f"Generated {len(entries):,} headwords; skipped {skipped:,} unusable blocks")


if __name__ == "__main__":
    main()
