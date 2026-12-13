# OCR model assets

Scrupulous embeds Robert Knight's author-published ONNX pair used by `ocrs` 0.13 and PdfCraft. The source URLs are those in the [upstream download script at commit `0c82644`](https://github.com/robertknight/ocrs/blob/0c826441362a701c55560fefc17bf356b6d1037e/ocrs/examples/download-models.sh). The files are pinned by SHA-256, downloaded from the author's model bucket, and bundled unchanged:

| File | Source | SHA-256 |
|---|---|---|
| `text-detection.onnx` | [Author's detection model](https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx) | `a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe` |
| `text-recognition.onnx` | [Author's recognition model](https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx) | `86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5` |

The models are licensed under **Creative Commons Attribution-ShareAlike 4.0 International**, copyright Robert Knight. See the [upstream model card](https://huggingface.co/robertknight/ocrs/blob/df0edd170279ab971b53e094c627255a87e1a503/README.md), [training repository](https://github.com/robertknight/ocrs-models), and bundled [license text](CC-BY-SA-4.0.txt). Training data includes HierText and synthetic text. These weights are unmodified; the ShareAlike license applies to the model assets, separately from Scrupulous's code license.

RTen loads these embedded weights without runtime network access or external OCR tools. The recognition alphabet is explicitly matched to training (including the euro class). The basic Latin recognizer is intended for English; it does not provide accented or non-Latin OCR.

The former January 2024 `.rten` weights were replaced: with the current OCR stack their detector classified nearly a whole clean screenplay page as text, producing mostly stray characters. Runtime-generated Courier Prime scan tests exercise the shipped model pair, including faded/skewed pages, all quarter-turn orientations, dense pages, dual dialogue and complete image-only PDF imports. No external models or local document corpus are needed for these tests.

To verify the bundled pair, run `shasum -a 256 assets/ocrs/*.onnx` from the repository root and compare the results with the table above. The source URLs can change upstream; any replacement must be reviewed, hash-pinned and tested together as a pair.
