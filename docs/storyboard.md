# Storyboard drawing

Choose **New Storyboard** in File or the welcome screen. Scene Headings divide shots by location. Each Shot Panel combines its drawing with Action Description and Dialogue fields. The shared title bar, window controls and icon toolbar work like the other document modes.

## Appearance

Storyboard uses the basic Light, Dark, and Dark with Light Page modes. It ignores page color presets and custom page colors. Use the sun/moon icon at the right of the status bar to cycle modes. Dark mode uses a dark drawing surface; Dark with Light Page keeps that surface white. Appearance changes do not rewrite saved artwork colors. Writing page presets remain available when returning to a writing document.

## Drawing and editing

- **Pencil (B)** captures a stroke and converts it to a smooth, editable Bézier path. Adjust Pencil smoothing in Vector properties. Zero smoothing retains the captured polyline.
- **Pen (P)** places corner anchors with clicks and smooth anchors with drags. Click the first anchor to close a path, or press Enter to finish an open path. Switching tools, saving or changing documents completes the pending path. Escape cancels it.
- **Select / Move (V)** picks objects by their stroke or filled interior. Shift-click toggles objects in the selection. Drag an empty area to select the objects enclosed by a marquee. Drag selected artwork to move it; Alt-drag duplicates it.
- **Edit Points (A)** exposes anchors and Bézier handles. Drag an anchor to move it with its handles. Drag a handle to change the curve; Alt-drag breaks its smooth tangent. Double-click a curve to insert an anchor without changing its shape. Delete removes the selected anchor when the path has enough remaining points.
- **Rectangle (R), Ellipse (O), Line (L), Arrow** create primitives. Shift constrains rectangles/ellipses to squares/circles and lines/arrows to 45-degree angles. Alt draws from the center.
- **Eraser (E)** removes entire vector objects. Hidden and locked objects are protected from picking and editing.

Selected objects display eight resize handles and a rotation handle. Shift preserves proportions while resizing and snaps rotation to 15-degree increments. Alt resizes around the center. Geometry remains vector-based through all transformations.

## Properties and layers

The toolbar sets the stroke color and width. These controls also update selected objects. **Vector properties**, beside the active drawing, provides fill color, opacity, smoothing, snapping, an optional grid, and smooth/corner and open/closed path controls. **To Front** and **To Back** change stacking order. The **Layers** list selects individual objects and toggles visibility or locking.

Press Cmd/Ctrl+A with the drawing focused to select all visible, unlocked objects. Cmd/Ctrl+D duplicates the selection. Arrow keys nudge it by one drawing unit; Shift increases the step to ten. Delete removes selected objects. Text fields retain their normal editing shortcuts.

Ctrl/Cmd+wheel zooms the active panel. Space-drag or middle-drag pans it. **Reset view** returns to the fitted drawing. **Copy SVG** copies the visible artwork as editable SVG. **Import SVG…** adds SVG paths to the active Shot Panel, and **Export SVG…** saves its visible artwork. Imported paths retain curves, colors, fill, stroke width, opacity, and stacking order. Text becomes outlines when its fonts are available. Embedded images are omitted; gradient/pattern paints are simplified and reported. Compound paths are imported as separate objects, so holes in compound fills may not be preserved.

Completed drawing gestures, transforms, path edits and layer changes are undoable. Continuous property edits are grouped. Undo during a pending pen path cancels that draft while preserving the existing artwork. Escape cancels a live drawing or transformation.

## Persistence and source

Save a standalone storyboard as `.scrupulous-board` or the full workspace as `.scrupulous-project`. Shapes, control points, transforms, styles and layer flags are included in saves and recovery. Older `.scrupulous` drawings load with their original stroke and an identity transform.

The interaction design and transform-cage pivot/proportion behavior draw from the local Graphite source, especially its select, pen, path, freehand and transformation-cage tools. Scrupulous retains its own document model and egui renderer and uses kurbo for Bézier geometry. See [attribution](../ATTRIBUTION.md) and [Graphite's MIT notice](licenses/Graphite-MIT.txt), also available in About Scrupulous.
