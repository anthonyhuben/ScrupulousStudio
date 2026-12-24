# Webster’s American Dictionary (1828)

This directory contains data derived from the 62,391 rows of the [Webster 1828 CSV](https://github.com/akaitsurugi/webster1828/blob/b52403774b5b24d01377bbab29f642be226e9bb4/webster1828.csv) by [akaitsurugi](https://github.com/akaitsurugi). The source repository distributes its digital edition under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Its license is included in `LICENSE.txt`.

The generated `.dict` files contain 62,388 distinct headwords, grouped by first letter. Definitions are converted from HTML to plain text with paragraph breaks, and duplicate headwords are combined. The `words/` directory contains corresponding lowercase lists, one headword per line. `other` holds headwords outside A–Z. These adaptations are distributed under CC BY-SA 4.0. The source CSV is used only to regenerate the data and is excluded from the repository and application.

Source revision `b52403774b5b24d01377bbab29f642be226e9bb4`

CSV SHA-256 `5ba9750ae13e3938441721d00677f8eacf45b63bd631639de247155892e54fb0`

To regenerate, download the linked CSV, install the `brotli` command-line tool, and run from `crates/suggest`

```sh
python3 scripts/build_webster1828.py /path/to/webster1828.csv
```

The historical dictionary may contain outdated language and views. The source project notes that additional entries remain in progress; those entries are not included here.
