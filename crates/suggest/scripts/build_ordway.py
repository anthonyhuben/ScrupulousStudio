#!/usr/bin/env python3
"""Generate Ordway’s alphabetical lists from an external Gutenberg text file."""

import argparse
import hashlib
import json
import re
import string
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "assets" / "ordway1913"
SOURCE_SHA256 = "b9408de38ecde7a1e3032c3ef512a865de2347051e04bdf6349369ac827199bd"
HEAD = re.compile(r"^=([^=\n]+)=", re.M)
POS = re.compile(r"^[\s,]*_((?:n|v|a|ad|conj|interj|prep|p\.p)\.(?:\s+pl\.)?)_\s*", re.I)


def clean_word(value):
    value = " ".join(value.replace("_", "").replace("=", "").split()).strip(" .,:;")
    if not value or len(value) > 60 or len(value.split()) > 6:
        return None
    if not all(char.isalpha() or char in " '’ -" for char in value):
        return None
    return value.lower().replace("’", "'")


def groups(text):
    # Parenthetical explanations and notes about inflections are not terms.
    text = re.sub(r"\([^()]*\)", "", text)
    text = text.replace("_or_", ",")
    result = []
    for group in text.split(";"):
        terms = []
        for part in group.split(","):
            part = re.sub(r"\s+and the p\.p\..*", "", part, flags=re.I)
            part = re.sub(r"^\s*(?:or|and)\s+", "", part, flags=re.I)
            word = clean_word(part)
            if word and not word.startswith(("the p.p.", "see ")) and word not in terms:
                terms.append(word)
        if terms:
            result.append(terms)
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path, help="downloaded Gutenberg pg73237.txt")
    source = parser.parse_args().source.read_bytes()
    if hashlib.sha256(source).hexdigest() != SOURCE_SHA256:
        raise SystemExit("Unexpected Gutenberg source checksum")
    text = source.decode("utf-8").replace("\r\n", "\n")
    text = text.split("=Abandon.=", 1)[1].split("*** END OF THE PROJECT GUTENBERG", 1)[0]
    text = "=Abandon.=" + text
    text = re.sub(r"^=Ant\.=[ \t]*", "ANT. ", text, flags=re.M)
    text = re.split(r"^[-]{10,}\s*$", text, maxsplit=1, flags=re.M)[0]
    heads = list(HEAD.finditer(text))
    entries = {}
    for i, head in enumerate(heads):
        body = text[head.end():heads[i + 1].start() if i + 1 < len(heads) else len(text)]
        body = re.sub(r"^[ \t]*[A-Z][ \t]*$", "", body, flags=re.M)
        names = [clean_word(name) for name in head[1].split(",")]
        # Some entries list an alternate spelling before the definition.
        while alias := re.match(r"^[\s,]*(?:or\s+)?=([^=\n]+)=", body, re.I):
            names.append(clean_word(alias[1]))
            body = body[alias.end():]
        pos = POS.match(body)
        part_of_speech = pos[1].lower() if pos else None
        if pos:
            body = body[pos.end():]
        pieces = re.split(r"\bANT\.[ \t]*", body, maxsplit=1)
        references = []
        if re.match(r"^[\s,]*_see_", pieces[0], re.I):
            references = [word for value in re.findall(r"=([^=\n]+)=", pieces[0])
                          if (word := clean_word(value))]
            synonyms = []
        else:
            synonyms = groups(pieces[0])
        antonyms = groups(pieces[1]) if len(pieces) == 2 else []
        if not synonyms and not antonyms and not references:
            continue
        sense = {"part_of_speech": part_of_speech, "synonyms": synonyms,
                 "antonyms": antonyms, "references": references}
        for name in filter(None, names):
            entry = entries.setdefault(name, {"word": name, "senses": []})
            if sense not in entry["senses"]:
                entry["senses"].append(sense)

    index_dir = ROOT / "index"
    word_dir = ROOT / "words"
    index_dir.mkdir(parents=True, exist_ok=True)
    word_dir.mkdir(parents=True, exist_ok=True)
    for letter in string.ascii_lowercase + "_":
        name = letter if letter != "_" else "other"
        shard = {word: entry for word, entry in sorted(entries.items())
                 if (word[0] if word[0] in string.ascii_lowercase else "_") == letter}
        data = json.dumps(shard, ensure_ascii=False, separators=(",", ":")).encode()
        (index_dir / f"{name}.zlib").write_bytes(zlib.compress(data, 9))
        (word_dir / f"{name}.txt").write_text(
            "".join(f"{word}\n" for word in shard), encoding="utf-8"
        )
    print(f"Generated {len(entries):,} headwords")


if __name__ == "__main__":
    main()
