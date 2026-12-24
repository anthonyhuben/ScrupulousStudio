# Edith B. Ordway’s Synonyms and Antonyms (1913)

The generated lists are derived from [Project Gutenberg ebook 73237](https://www.gutenberg.org/ebooks/73237), the 1913 edition published by George Sully and Company. Gutenberg identifies the work as public domain in the United States. Richard Tonsing and Distributed Proofreaders prepared the transcription from Internet Archive images.

`words/` contains alphabetical headword lists split by first character. `index/` contains the matching compressed synonym and antonym groups, including parts of speech and explicit references where available. The original source files are excluded from the repository and application.

To regenerate, download [the plain text source](https://www.gutenberg.org/cache/epub/73237/pg73237.txt) and run from `crates/suggest`

```sh
python3 scripts/build_ordway.py /path/to/pg73237.txt
```

Source SHA-256 `b9408de38ecde7a1e3032c3ef512a865de2347051e04bdf6349369ac827199bd`
