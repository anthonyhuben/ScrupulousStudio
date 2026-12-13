# Webster's Revised Unabridged Dictionary (1913)

This folder contains the complete `web1913` dictionary in sorted, per-letter
shards. Each block has separate Brotli frames for headwords and JSON records,
so autocomplete can use just the headwords. During conversion, legacy Webster
accent codes and pronunciation marks are rendered with Unicode characters. The
source's fixed-width line wraps are reflowed, while definition paragraphs and
distinct headword entries stay separate for structured display.

The source data is the StarDict conversion of `dict.org`'s `web1913` database,
repackaged at <https://github.com/ahacop/websters-dict-1913-stardict>. That
repository identifies the text as the public-domain 1913 *Webster's Revised
Unabridged Dictionary*, edited by Noah Porter and published by C. & G. Merriam
Co. The original Project Gutenberg transcription is ebook #29765:
<https://www.gutenberg.org/ebooks/29765>.

The archive was converted with Python and the `brotli` command-line tool:

```sh
python3 scripts/build_webster_shards.py /path/to/stardict-dictd-web1913-2.4.2
```

The downloaded archive's SHA-256 is recorded in this directory's source note
in `SOURCE-SHA256.txt`.
