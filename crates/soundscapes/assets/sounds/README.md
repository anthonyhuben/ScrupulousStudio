# FocusWriter typewriter recordings

`keyany.wav` and `keyenter.wav` were copied byte for byte at the user's explicit request from `(Inspiration)/focuswriter/resources/sounds` on 2026-10-14. They are the original general-key and Enter/carriage-return effects used by FocusWriter. Both are stereo 16-bit PCM at 44,100 Hz; durations are approximately 0.270 and 0.557 seconds.

FocusWriter is by Graeme Gott, [GottCode](https://gottcode.org/focuswriter/). The supplied source distribution uses GPL-3.0-or-later; its full `COPYING` file is retained unchanged as `FocusWriter-COPYING.txt`. No separate creator or license for these two WAVs was identified in that distribution. These copied assets retain their upstream terms; Scrupulous's audio playback and typewriter UI are independently written Rust.

SHA-256 checksums of the unchanged upstream files:

| File | SHA-256 |
|---|---|
| `keyany.wav` | `b7fedd7f2ab6c72f30441828738396d2debffc751a36975c4b51e7cd938a7298` |
| `keyenter.wav` | `4da284f420382d52897a7c12bc1d31762d94f34df9738428af5527fd324148cd` |
| `FocusWriter-COPYING.txt` | `8ceb4b9ee5adedde47b31e975c1d90c73ad27b6b165a1dcd80c7c545eb65b903` |

The Soundscapes crate embeds both WAVs for offline playback. Its background worker plays the cues directly through the native audio device.
