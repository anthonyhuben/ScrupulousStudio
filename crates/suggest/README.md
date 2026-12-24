# Scrupulous-Suggest

Suggest is the Studio workspace crate for offline English spelling and grammar checks. It includes screenplay and novel rules, spelling suggestions, custom dictionaries, word completion, and WordNet, Webster, Roget and Wiktionary lookup. The editor uses Suggest for proofing, and Switcher uses its word lists for PDF OCR.

Other applications can use Suggest as a path dependency from a directory alongside Studio.

```toml
[dependencies]
scrupulous-suggest = { path = "../ScrupulousStudio/crates/suggest" }
```

Use `check_text` to check spelling and screenplay action grammar with the default options. Issues use UTF-8 byte offsets into the input text.

```rust
use scrupulous_suggest::check_text;

let text = "This is is a sentnce.";
for issue in check_text(text) {
    println!("{} ({:?})", &text[issue.start..issue.end], issue.kind);
}
```

Use `check_screenplay_text_with` or `check_novel_text_with` to choose the block type and proofing options. [Grammar rule catalog](docs/grammar-rules.md)

Build and test from the Studio workspace root with Rust 1.95 or newer.

```sh
cargo build --locked -p scrupulous-suggest
cargo test --locked -p scrupulous-suggest
```

Run the dictionary maintenance scripts from `crates/suggest` so their relative asset paths resolve to the crate. Rebuilding the Wiktionary and Webster dictionary shards requires the `brotli` command-line tool. Cargo compresses the character names and spelling text shards at build time. Spelling records store a shared prefix and suffix before zlib compression.

The code is dual-licensed under MIT and Apache-2.0. [Bundled data licenses and rule attribution](ATTRIBUTION.md)

Roget’s 1911 thesaurus uses alphabetized plain-text word lists and compressed per-letter indexes. See [source notes](assets/roget1911/README.md) for regeneration and licensing.

Webster’s 1828 dictionary has separate A–Z word lists and lookup shards alongside Webster’s 1913 edition. Use `webster1828::lookup` or `webster1828::suggest` for the earlier edition. See [source notes](assets/webster1828/README.md) for regeneration and licensing.

Fallows’ 1898 synonym and antonym lists are split by first character. Use `fallows::lookup` or `fallows::suggest` for offline lookup. See [source notes](assets/fallows1898/README.md) for regeneration and attribution.

Ordway’s 1913 lists use the same letter layout. Use `ordway::lookup` or `ordway::suggest` for offline lookup. See [source notes](assets/ordway1913/README.md).
