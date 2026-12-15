# Compact English Wiktionary data

This folder contains the English dictionary from Teal Dulcet's
[compact-dictionaries project](https://github.com/tdulcet/compact-dictionaries),
which prepares compact per-language JSONL files from English Wiktionary using
[Kaikki.org / Wiktextract](https://kaikki.org/index.html).

The source file was downloaded on 2026-11-01 from:

`https://gitlab.com/tdulcet/compact-dictionary/-/raw/main/wiktionary/dictionary-en.json?inline=false`

- Source size: 125,456,390 bytes
- Source SHA-256: `1ac6a4f368ba07153259efb3d5f10eedbc7796de261dc92afbcd8df3337c225a`
- Entries: 1,068,861
- Original compact file size: approximately 119.6 MiB
- Bundled compressed dictionary: approximately 29 MiB

`english/` stores the original JSON records in sorted first-character shards
(`a`–`z` and `other`). Within each shard, each block has separate Brotli frames
for headwords and records. Autocomplete reads the headwords, and a definition
lookup reads the records for the matching block. Rebuild with Python and the
`brotli` command-line tool:

```sh
python3 scripts/build_wiktionary_shards.py /path/to/dictionary-en.json
```

`assets/spelling/WiktionaryWords/` contains the unique lowercase English
headwords from this dataset in A-Z and Other text shards. Exact spellings
already present in any other `assets/spelling/` word-list folder are excluded.
The list currently contains 677,147 new spellings from the 1,068,861 source
records. Rebuild it from the bundled compressed shards with:

```sh
python3 scripts/build_wiktionary_wordlist.py
```

The app loads these list shards only when the experimental Wiktionary Words
completion option is enabled. The list does not affect spelling checks.

`rhymes.zlib` contains groups of headwords with the same stressed IPA ending.
It is derived from pronunciation records in the bundled shards and ranked using
the bundled Moby single-word list. Quick Query combines these results with the
CMUdict rhyme index, which improves coverage of common North American
pronunciations. Regenerate the Wiktionary index after updating the English shards:

```sh
python3 scripts/build_wiktionary_rhymes.py
```

## Attribution and licensing

Dictionary text is by Wiktionary contributors. The extraction and processing
tools are Wiktextract (Kaikki.org), and the compact dataset is prepared by
Teal Dulcet. The compact-dictionaries project declares its data under CC BY-SA
3.0 and the GNU Free Documentation License. English Wiktionary's current
copyright notice offers entry text under CC BY-SA 4.0 and GFDL 1.1 or later.
The relevant license texts are included in `licenses/`. The bundled data is a
lossless reordering and compression of the compact JSONL source.

Sources:

- <https://github.com/tdulcet/compact-dictionaries>
- <https://kaikki.org/dictionary/rawdata.html>
- <https://en.wiktionary.org/wiki/Wiktionary:Copyrights>
- <https://creativecommons.org/licenses/by-sa/3.0/>
- <https://creativecommons.org/licenses/by-sa/4.0/>
- <https://www.gnu.org/licenses/fdl-1.3.html>
