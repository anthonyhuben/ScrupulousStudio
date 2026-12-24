# Samuel Fallows’ Synonyms and Antonyms (1898)

The generated lists come from [Project Gutenberg ebook 51155](https://www.gutenberg.org/ebooks/51155), a digitization of Fallows’ 1898 dictionary. Gutenberg identifies the work as public domain in the United States. The transcription credits Serendip Clip, with digitization and corrections by Steve Wood and HTML by Robert Tonsing. The source notes that OCR errors remain.

`words/` contains alphabetized headwords split by first character. `index/` contains the corresponding compressed synonym, antonym and cross-reference lists. The original source files are excluded from the repository and application. The generated data omits the appendices and unusable OCR fragments. References are resolved only when the target explicitly lists the headword.

To regenerate, download [the plain text source](https://www.gutenberg.org/cache/epub/51155/pg51155.txt) and run from `crates/suggest`

```sh
python3 scripts/build_fallows.py /path/to/pg51155.txt
```

Source SHA-256 `984027cf3c918c1bb1ebed47248ba58373fa8efdac78cef33eb886a26b920f0a`
