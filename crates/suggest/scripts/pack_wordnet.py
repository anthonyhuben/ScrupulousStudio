#!/usr/bin/env python3
"""Pack Open English WordNet Plus WNDB files into a compact binary archive."""

import io
import os
import struct
import urllib.request
import zipfile
import zlib

ZIP_PATH = "/tmp/english-wordnet-2025-plus.zip"
URL = "https://en-word.net/static/english-wordnet-2025-plus.zip"
OUT_PATH = "assets/wordnet/oewn_plus.dat"

FILES = [
    "index.noun",
    "data.noun",
    "noun.exc",
    "index.verb",
    "data.verb",
    "verb.exc",
    "index.adj",
    "data.adj",
    "adj.exc",
    "index.adv",
    "data.adv",
    "adv.exc",
]

def main():
    if not os.path.exists(ZIP_PATH):
        print(f"Downloading {URL}...")
        urllib.request.urlretrieve(URL, ZIP_PATH)

    print(f"Opening {ZIP_PATH}...")
    with zipfile.ZipFile(ZIP_PATH) as z:
        # Find prefix folder in zip
        names = z.namelist()
        prefix = ""
        for n in names:
            if n.endswith("index.noun"):
                prefix = n[:-len("index.noun")]
                break

        out = io.BytesIO()
        out.write(b"SCWNPLUS\x01")
        out.write(struct.pack(">I", len(FILES)))

        total_uncompressed = 0
        total_compressed = 0

        for fname in FILES:
            zip_entry = prefix + fname
            raw = z.read(zip_entry)
            comp = zlib.compress(raw, 9)

            total_uncompressed += len(raw)
            total_compressed += len(comp)

            fname_bytes = fname.encode("utf-8")
            out.write(struct.pack(">H", len(fname_bytes)))
            out.write(fname_bytes)
            out.write(struct.pack(">II", len(raw), len(comp)))
            out.write(comp)
            print(f"  {fname:12s}: {len(raw):8d} bytes -> {len(comp):8d} bytes")

        result = out.getvalue()
        os.makedirs(os.path.dirname(OUT_PATH), exist_ok=True)
        with open(OUT_PATH, "wb") as f:
            f.write(result)

        print(f"Written {OUT_PATH}: {len(result)} bytes ({len(result) / 1024 / 1024:.2f} MB)")
        print(f"Uncompressed total: {total_uncompressed} bytes ({total_uncompressed / 1024 / 1024:.2f} MB)")

if __name__ == "__main__":
    main()
