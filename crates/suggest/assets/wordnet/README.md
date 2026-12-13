# Open English WordNet Plus & Open English NameNet

This directory bundles lexical data from:
1. **Open English Wordnet (OEWN 2025 Plus)**: https://github.com/globalwordnet/english-wordnet
2. **Open English NameNet**: https://github.com/globalwordnet/english-namenet

## Overview
Open English WordNet is an open-source lexical database of the English language developed by the Global WordNet Association, building on Princeton WordNet 3.1. The **2025 Plus Edition** incorporates manual and Wikidata-derived proper nouns from Open English NameNet, providing comprehensive coverage of common nouns, verbs, adjectives, adverbs, and names of historical figures, mythological characters, geographic places, and artistic works.

`oewn_plus.dat` bundles the WNDB index and data files (`index.noun`, `data.noun`, `noun.exc`, `index.verb`, `data.verb`, `verb.exc`, `index.adj`, `data.adj`, `adj.exc`, `index.adv`, `data.adv`, `adv.exc`) in a per-file compressed zlib container for offline, instant-lookup dictionary and thesaurus access in Scrupulous.

The spell checker uses the five Moby Word II lists in `assets/spelling/` as its main vocabulary, with additional entries from the first-character shards in `assets/spelling/ScrupulousWordsStandard/` and `assets/spelling/ScrupulousWordsUncensored/`. The bundled WordNet data remains available to the offline dictionary and thesaurus engine.

## License
Open English WordNet and Open English NameNet are released under the Creative Commons Attribution 4.0 International License (CC-BY 4.0). Princeton WordNet is Copyright 2011 by Princeton University under the WordNet 3.1 License.

The source-data notice is in `LICENSE.txt`. Spelling-list license and attribution notices are in `assets/spelling/Dictionary-LICENSE.txt`.
