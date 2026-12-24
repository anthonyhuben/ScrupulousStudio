# Roget’s Thesaurus (1911)

Source: Project Gutenberg ebook 22, the MICRA electronic edition derived from
the 1911 thesaurus. The source describes its additions and editorial conventions.
The original download is excluded from the repository. The Gutenberg license is
retained in `LICENSE-GUTENBERG.txt`.
The 1911 work is public domain in the United States. Check local rules for
redistribution in other jurisdictions.

- Download: https://www.gutenberg.org/cache/epub/22/pg22.txt
- Source notes: https://www.gutenberg.org/ebooks/22
- SHA-256 of the source download:
  `b4ba0c94a1212c8f92245f2c408e7272a9b0b2dcc1613fb315c8a3e04e6cd3be`

Download the source above, then run `python3 scripts/build_roget.py /path/to/pg22.txt`
from `crates/suggest` to regenerate
the alphabetized plain-text word lists, compressed word-to-concept indexes,
and concept records. The generator checks the source checksum. Word extraction
omits annotations and cross-references where recognized. The lists contain
conceptual associations across parts of speech, and entries are not guaranteed
to be interchangeable synonyms.
