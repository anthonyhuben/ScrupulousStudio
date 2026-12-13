# Shared UI theme

[crates/ui/src/theme.rs](../crates/ui/src/theme.rs) owns the app's interface palette and shared control accents.

- `ACCENT_LIGHT` and `ACCENT_DARK` define the Inspector's green/teal colors for every mode.
- `secondary_accent` supplies a second green for related labels and chart categories.
- `Palette::new` supplies app surfaces, ink, borders, accents, and default selection colors.
- `Palette::for_appearance` adds the writer's document paper, ink, and selection preferences.
- `apply_control_accent` applies matching selection, hover, and focus colors to egui controls, with a caret that follows document ink for readable custom paper. The app applies it globally.
- `apply_workspace_accent` reuses those controls with the green caret on app-colored editing surfaces; modes can reapply it after creating their own visuals.
- `selection_fill` derives a subtle highlight from the actual background and accent.

Mode code should get colors from `ScriptApp::palette()` and use the shared toolbar controls in `chrome.rs`. Use `workspace_toolbar_btn` for active tool buttons, including Pitch Deck and Storyboard tools. Avoid embedding interface accent RGB values in mode files.

For overlays on a light or dark canvas, use `accent_color` with the canvas brightness. Subtitle cue cards and Storyboard drawing handles use this so Dark with Light Page remains readable.

Document themes, authored slide backgrounds, artwork, revision colors, and color-picker swatches represent content and retain their chosen colors. New modes inherit the shared green interface defaults without changing those content colors.
