#!/usr/bin/env python3
"""Build the searchable Roget concept index from the Gutenberg text."""
import argparse
import hashlib
import json
import re
import zlib
import string
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "assets" / "roget1911"
parser = argparse.ArgumentParser()
parser.add_argument("source", type=Path, help="downloaded Gutenberg pg22.txt")
source = parser.parse_args().source.read_bytes()
EXPECTED = "b4ba0c94a1212c8f92245f2c408e7272a9b0b2dcc1613fb315c8a3e04e6cd3be"
if hashlib.sha256(source).hexdigest() != EXPECTED:
    raise SystemExit("Unexpected Gutenberg source checksum")
text = source.decode("utf-8").replace("\r\n", "\n")
text = text.split("*** END OF THE PROJECT GUTENBERG EBOOK", 1)[0]
heads = list(re.finditer(r"^#(\d+)\.[ \t]*(.*)", text, re.M))
concepts = []
index = {}

def clean_term(value):
    value = re.sub(r"\[[^\]]*\]|\{[^}]*\}|\([^)]*\)", "", value)
    value = re.sub(r"^(?:N|V|Adj|Adv|Phr|Int|Prep)\.\s*", "", value.strip(), flags=re.I)
    value = value.replace("_", "").strip(" .:|!*'’\t\n")
    value = re.sub(r"\s+", " ", value)
    if not 2 <= len(value) <= 60 or len(value.split()) > 5:
        return None
    if not re.fullmatch(r"[A-Za-z]+(?:['’ -][A-Za-z]+)*", value):
        return None
    if value.lower().startswith(("see ", "not ", "as ", "the ", "a ")):
        return None
    return value

for i, match in enumerate(heads):
    number = int(match[1])
    if number != i + 1:
        raise SystemExit(f"Unexpected concept number {number}")
    block = text[match.start():heads[i+1].start() if i+1 < len(heads) else len(text)]
    # Headings between concepts belong to the next section, not this entry.
    block = re.split(r"^\s*(?:CLASS [IVX]+|SECTION [IVX]+\.|\(Division \([IVX]+\)\.)", block, maxsplit=1, flags=re.M)[0]
    block = re.sub(r"^#\d+\.\s*", "", block)
    title, sep, body = block.partition("—")
    if not sep:
        title, _, body = block.partition("\n")
    title = re.sub(r"\s+", " ", title.replace("_", "")).strip(" .")
    if len(title) > 150:
        title = title[:150].rsplit(" ", 1)[0]
    body = re.sub(r"\s+", " ", body.replace("_", "")).strip()
    # Index individual terms, omitting cross-references and annotations.
    searchable = re.sub(r"\[[^\]]*\]|\{[^}]*\}|\([^)]*\)", "", body)
    searchable = re.sub(r"\b(?:N|V|Adj|Adv|Phr|Int|Prep)\.\s*", ",", searchable, flags=re.I)
    terms = []
    seen = set()
    for part in re.split(r"[,;]|\.\s+", searchable):
        if "&c" in part or re.search(r"\d", part):
            continue
        term = clean_term(part)
        if term and term.lower() not in seen:
            seen.add(term.lower())
            terms.append(term)
    title_term = clean_term(title)
    if title_term and title_term.lower() not in seen:
        terms.insert(0, title_term)
    concepts.append({"number": number, "title": title, "terms": terms})
    for term in terms:
        index.setdefault(term.lower().replace("’", "'"), []).append(i)

if len(concepts) != 1000:
    raise SystemExit(f"Expected 1000 concepts, got {len(concepts)}")
def write_compressed(path, value):
    packed = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()
    path.write_bytes(zlib.compress(packed, 9))

write_compressed(ROOT / "concepts.zlib", concepts)
shards = ROOT / "index"
shards.mkdir(exist_ok=True)
word_lists = ROOT / "words"
word_lists.mkdir(exist_ok=True)
buckets = {letter: {} for letter in string.ascii_lowercase + "_"}
for word, ids in index.items():
    initial = word[0] if word[0] in string.ascii_lowercase else "_"
    buckets[initial][word] = ids
for letter, words in buckets.items():
    name = letter if letter != "_" else "other"
    write_compressed(shards / f"{name}.zlib", words)
    (word_lists / f"{name}.txt").write_text("".join(f"{word}\n" for word in sorted(words)), encoding="utf-8")
print(f"{len(concepts)} concepts, {len(index)} indexed terms")
