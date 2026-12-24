# ScrupulousWords expansion sources

## Oxford English Dictionary historical headwords

The Standard lists include 349 selected headwords from the supplied
Internet Archive OCR of the original *New English Dictionary on Historical
Principles* volumes (1888–1928), commonly known as the Oxford English
Dictionary. The additions are recorded in [ScrupulousWords-OED.txt](ScrupulousWords-OED.txt).
Only spellings are included.

Candidates were compared against all bundled spelling lists after lowercase
NFC normalization and hyphen removal for comparison. The selection contains
single Latin-alphabet words of 3–40 letters. Of the additions, 208 also occur
in bundled historical dictionary or thesaurus headword lists and 141 have
an explicit uppercase cross-reference in another supplied OED entry. Several
suspected OCR errors and common misspellings were excluded.

This is a conservative selection. Other extracted candidates remain unadded
because the OCR makes their spelling uncertain. Some genuine historical
spellings are therefore absent, and the selected OCR readings may still
contain errors.

## Earlier expansions

The 2026-10-31 expansions preserve every previous entry and add spellings
absent from all five bundled Moby Word II categories. Comparisons lowercase
entries and remove Moby's hyphens, as documented in README.txt.

| List | Original | First additions | Second additions | Current total |
| --- | ---: | ---: | ---: | ---: |
| ScrupulousWordsStandard | 6,273 | 15,207 | 26,328 | 47,808 |
| ScrupulousWordsUncensored | 1,813 | 920 | 519 | 3,252 |

The first expansion had the following results:

| List | Before | Added | After |
| --- | ---: | ---: | ---: |
| ScrupulousWordsStandard | 6,273 | 15,207 | 21,480 |
| ScrupulousWordsUncensored | 1,813 | 920 | 2,733 |

## English Speller Database (ESDB/SCOWL)

- Upstream: <https://github.com/en-wl/wordlist>
- Release: `rel-2026.02.25`
- Commit: `7e99edab8e32f9f9ea2b15f249ca8d4d67237410`
- Source archive: <https://codeload.github.com/en-wl/wordlist/zip/refs/tags/rel-2026.02.25>
- Archive SHA-256: `98c973dd3326bbc7aa3373a7e6460065d04ed1f9a57b66dc362f80298fbf6fec`
- License notice: [ESDB-LICENSE.txt](ESDB-LICENSE.txt)

Generate the candidate word list from the extracted release directory with:

```sh
python3 combine.py create-db scowl.db
python3 scowl word-list 70 A,B,Z,C 5 \
  --wo-poses=abbr --apostrophe=False --categories=,hacker \
  --nosuggest=vulgar-1,vulgar-2,vulgar-3,offensive-1,offensive-2,offensive-3 \
  > candidates.txt
```

This selects size 70 and smaller, American, British (-ise and Oxford -ize),
and Canadian spellings, with variant levels through 5. The ordinary and hacker
categories are included. Australian-specific data and sizes above 80 are not
used. Size 70 includes less common spellings as well as common vocabulary.

Only already-lowercase candidates are retained; capitalized proper names are
not converted into ordinary vocabulary. Abbreviations, possessives, spaced
phrases, hyphenated phrases, digits, and symbols are excluded by the extraction
settings. Accents are retained and text is normalized to Unicode NFC.

The `/!` usage marker routes vulgar and offensive words to Uncensored and is
removed from the stored spelling. Additional reviewed forms such as `smartarse`,
`smartarses`, `shitwork`, and `wanking` also go to Uncensored. Neutral identity,
medical, and ordinary vocabulary remain in Standard; a substring such as `sex`
or `cock` is not itself a reason to classify an entry as vulgar.

After deduplication and classification, ESDB supplies 15,187 of the new Standard
spellings and 48 of the new Uncensored spellings. Examples include `copyeditor`,
`nanotube`, `petabytes`, `quesadillas`, `telecommuted`, and `underfunded`.

## cuss

- Upstream: <https://github.com/words/cuss>
- Commit: `6bab3fef250481e34ba55bc400fac5c6d25f1429`
- Pinned source archive: <https://codeload.github.com/words/cuss/zip/6bab3fef250481e34ba55bc400fac5c6d25f1429>
- License notice: [Cuss-LICENSE.txt](Cuss-LICENSE.txt)

Selected English headwords from `index.js` provide additional lexical coverage.
The list is a discovery source, not an automatic import of a profanity filter:
evasion spellings, misspellings, arbitrary concatenated phrases, proper names,
and ambiguous neutral blacklist entries are excluded. Only selected spellings
are included; package code, ratings, and descriptions are not bundled.

## Contributor curation

The [profane-words](https://github.com/zautumnz/profane-words) list was also
consulted for lexical discovery at commit
`4b08ea9d645c2211f46ef631a6badd094547b145`. Its notice is retained in
[ProfaneWords-LICENSE.txt](ProfaneWords-LICENSE.txt). As with cuss, candidates
were selected individually rather than importing the complete blacklist.

Additional selections cover established slang, regional profanity, explicit
adult slang, and missing inflections of the existing Uncensored inventory.
Examples include `asspull`, `camgirl`, `douchebro`, `kinkster`, `sexbot`,
`skullfuck`, `thundercunt`, and `wankbank`. Neutral additions such as `fatberg`
and `coprophile` are classified in Standard.

Inflection review accounts for consonant doubling (`bitchslapped`,
`buttchugging`, `rimjobbing`), y-to-ies plurals (`fuckbuddies`), irregular
plurals (`hotwives`, `cocksmen`), and comparatives (`sluttier`, `pissiest`).
New compound headwords are selected individually; swear prefixes and suffixes
are not combined into arbitrary new words. Existing headwords are retained.

## Second expansion (2026-10-31)

This pass adds 26,328 Standard and 519 Uncensored spellings to the previously
expanded lists. All entries from the first pass remain in their original
categories.

### Broader ESDB coverage

The same pinned ESDB release and extraction settings are used, with size `80`
in place of `70`:

```sh
python3 scowl word-list 80 A,B,Z,C 5 \
  --wo-poses=abbr --apostrophe=False --categories=,hacker \
  --nosuggest=vulgar-1,vulgar-2,vulgar-3,offensive-1,offensive-2,offensive-3 \
  > candidates-size80.txt
```

This adds specialist, regional, and less frequent spellings, including
`biomolecule`, `grapholect`, `photoautotrophs`, and `permethrin`. Size 80 is the
upper bound; the Australian-specific and UKACD notices for Australian data or
sizes above 80 do not apply to this extraction. The existing ESDB notice remains
applicable. The source contains 24,064 spellings absent from Moby and both
supplements at the start of this pass: 24,028 classified Standard and 36
classified Uncensored. Reviewed uncensored forms include `apeshit`, `dicked`,
`outbitching`, `ratshit`, and `superbitches`.

### Bundled Open English WordNet Plus

- Upstream: <https://github.com/globalwordnet/english-wordnet>
- Edition: the existing bundled OEWN 2025 Plus / Open English NameNet data
- Input: `assets/wordnet/oewn_plus.dat`
- Input SHA-256: `5bd2e35d267d0adc76fc6c8ad991368e0be85d588d85681b6f0d6f77af97e57a`
- Attribution and notice: [WordNet-LICENSE.txt](WordNet-LICENSE.txt)
- License: Creative Commons Attribution 4.0 International

Candidates are extracted from the word fields of the four WNDB `data.*` files
inside the bundled archive. Only already-lowercase, alphabetic, single-word
lemmas are selected. Capitalized names, underscore-separated phrases,
syntactically marked lemmas, and Roman numerals are excluded. Accents are
retained and NFC-normalized. Examples include `alphavirus`, `atorvastatin`,
`ghrelin`, `rotavirus`, and `zettabit`.

After excluding Moby and the first-pass supplements, 2,720 WordNet spellings are
selected. Some also occur among the ESDB size-80 candidates and are included
only once. Medical and identity vocabulary stay Standard; selected explicit
slang such as `findom`, `paypig`, `shirtlifter`, and `shtup` goes to Uncensored.
This is an extraction and selection of headwords; definitions, examples, and
semantic relationships are not copied into the spelling lists.

### Further slang selection and inflections

The pinned cuss and profane-words sources above supply additional selected
headwords, including regional and offensive slang. The same exclusions for
evasion spellings, typos, proper names, and arbitrary concatenated phrases
apply. Count-noun plurals and verb inflections are reviewed separately, with
explicit handling of forms such as `bedhopping`, `enshittifies`, `dickswung`,
`creampieing`, and `douchecanoeing`.

Additional lexical references consulted for individually selected spellings:

- <https://www.dictionary.com/browse/absofuckinglutely>
- <https://www.dictionary.com/culture/slang/bumbaclot>
- <https://www.collinsdictionary.com/dictionary/english/dickish>
- <https://www.urbandictionary.com/define.php?term=Unfuckwithable>

Only headwords and contributor-selected inflections are included from these
references; definitions and examples are not copied. Clinical terms such as
`autofellatio` and ordinary terms such as `bloodclot` remain in Standard.

## Validation

Both supplements are checked for lowercase NFC spellings, one entry per line,
sorted unique entries, correct A-Z/Other placement, no overlap between the
supplements, and no overlap with the union of all five Moby categories after
lowercasing and hyphen removal. The 135 Moby shards are unchanged.

The compiled proofing library is checked for spelling recognition, completion
membership, and prefix completion of the supplemental vocabulary, including
the 42,974 spellings added across both passes.
