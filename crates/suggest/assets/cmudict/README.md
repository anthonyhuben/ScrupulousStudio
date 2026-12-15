# Compact CMUdict indexes

The compressed files in this directory are derived from the Carnegie Mellon
Pronouncing Dictionary (CMUdict), a North American English pronunciation
dictionary maintained by Carnegie Mellon University's Speech Group. The source
is pinned to commit `74790861f652b15e4ac49015a90074ad62a27690` and has SHA-256
`81917843c7f44ce2b094ac63873c2c7a4cf802040792c455ba3ca406891c3d22`.
`LICENSE.txt` contains the upstream redistribution terms.

The indexes cover 117,493 alphabetic headwords and power Quick Query's offline
wordplay commands:

- `rhymes.zlib` groups words by the phonemes from their primary stressed vowel
  through the end of the word. Alternate pronunciations are retained.
- `near-rhymes.zlib` groups words with the same syllable count and final
  consonants, while allowing the last vowel sound to differ.
- `homophones.zlib` groups words with matching phoneme sequences, ignoring
  stress marks.
- `alliteration.zlib` groups words by their initial phoneme, including sound
  matches such as the silent `k` in *knight*.
- `syllables.zlib` records the syllable count for every alternate
  pronunciation.

Each word group places Moby single-word headwords first to give familiar words
priority in the inline answer. Rebuild the indexes from the pinned source file
with Python 3:

```sh
curl -L -o /tmp/cmudict.dict \
  https://raw.githubusercontent.com/cmusphinx/cmudict/74790861f652b15e4ac49015a90074ad62a27690/cmudict.dict
echo '81917843c7f44ce2b094ac63873c2c7a4cf802040792c455ba3ca406891c3d22  /tmp/cmudict.dict' | shasum -a 256 -c
cd crates/suggest
python3 scripts/build_cmudict_indexes.py /tmp/cmudict.dict
```

This data is independent of the Wiktionary indexes. Quick Query combines both
sources for perfect rhymes, using CMUdict on its own for the other commands.
