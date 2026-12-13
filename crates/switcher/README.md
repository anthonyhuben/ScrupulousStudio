# Scrupulous-Switcher

Switcher is the conversion crate in the Scrupulous Studio Cargo workspace. It handles screenplay and document import and export, including file adapters, format detection, export options, PDF/OCR, and conversion diagnostics. [Supported formats](../../docs/formats.md)

Use `convert(input_path, bytes, output_path)` to convert a document by file extension. Use `decode` or `decode_format` to import an editable `Document`, and `encode_export` or `encode_format_with_options` to export it. The library provides the archive encoders for rendered page images. Studio supplies the raster renderer and writes the resulting files.

Use `ExportFormat::FinalDraft13` or `fdx::FdxTargetVersion::FinalDraft13` for FDX revision 6. `FinalDraft12` targets revision 5. Ordinary FDX saves preserve the source revision. Revision 6 round trips preserve native paragraph and document IDs, run fonts, navigator tabs, and Story Map lanes. `fdx::write_native_with_report_for_version` writes a specific revision without Scrupulous extensions.

`ExportFormat::FinalDraft12Native` and `ExportFormat::FinalDraft13Native` write revisions 5 and 6 without Scrupulous extensions. Both revisions carry the screenplay’s page goal, smart-quote preference, and native UTF-16 selection. The switcher updates the selection when its paragraphs move or their text changes. The FDX diagnostics API inspects native XML and compares paragraph types, text, and scene measurements across exports.

Both revisions retain native title-page layout and running text. Cross-version exports translate native dialogue, typography, and outline defaults and recalculate scene page numbers and lengths using the target revision’s Normal leading. Returning to the original revision can restore its native text runs and scene measurements when the intermediate file retained Scrupulous metadata and the corresponding content still matches. Exporting a revision 6 document to Final Draft 12 with Scrupulous metadata also retains native script paragraph IDs, navigator settings, and Story Map lanes for a later export to Final Draft 13. Saving the file in Final Draft 12 can remove the extension. Native-only Final Draft 12 export reports omitted outline settings.

Highland import handles Fountain and Highland 2 Markdown TextBundles. The Highland diagnostics API reports which text part and screenplay syntax were selected, and compares native archives and editable paragraphs across exports.

Build the crate from the Studio workspace root with Rust 1.95 or newer. Studio's production build does not need ScrupulousSandbox; its test fixtures are documented in [Sandbox's integration test guide](../../../ScrupulousSandbox/README.md). [Studio build instructions](../../README.md#get-started)

```sh
cargo build --locked -p scrupulous-switcher
cargo test --locked -p scrupulous-switcher
```

The code is dual-licensed under MIT and Apache-2.0. The bundled OCR models are licensed separately. [Model attribution and license](assets/ocrs/README.md)
