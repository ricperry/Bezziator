# Duplicated inset / outset

Use **I** on an idle canvas, **Duplicate Inset / Outset** in F3/menu, or the Refinement inspector. Change **Offset distance (u)**, **Offset tolerance (u)** (default0.25) and optional **Remove crossing loops** during the captured-start preview.

Object/Subpath ownership includes all owned contours; explicit segments choose connected runs. A node/actual handle on a closed contour without explicit run picks selects that contour. All selected owners are processed, with one sibling copy per source object. Original geometry/source stays unchanged. Zero distance confirms an exact duplicate in one undoable edit.

Positive distance expands closed material and shrinks holes according to fill-rule; negative insets. Open runs move to their directed right for positive distance, remain open and retain source fill/style/transform. SVG may implicitly close an open filled chain for painting. Line/Cubic offsets are sampled/fitted, with miter limit4/bevel fallback and Free output controls. Q/Arc, cusps and ambiguous/collapsed compounds remain guarded. The tolerance/estimate is sampled, not certified. Optional loop removal acts within individual contours; it is not Boolean union. Unsafe or over-budget updates retain the last finite preview and block Apply.

**N/Back**, field Tab and field Enter retain preview. Canvas **Enter/LMB** or **Apply** confirms; **Esc/RMB/Cancel** restores exactly. Cached IDs survive settings revisits. Search/files/genuine deactivation cancel.

Format, **316 tests**, strict Clippy and build pass. Private Sway light1440×1000 checks covered +/-/zero revisits/cancel, zero duplicate, all15 selected segments across two owners, +10u fitted output (sampled~0.0629u), source preservation and Save/undo/redo/checkpoints. Dark18pt600×800 checked closed-node targeting, -15u raw loop, live cleanup toggles removing one loop, native fields/Settings, exact cancel and one-entry Save/undo/redo. Error cases were pure tests. Both saved files cold-reopened with exact authored IDs/modes/geometry. All four apps exited normally; owned helpers/sockets were verified absent. The full goal remains open.

[Before](before.svg) · [Saved offset](offset.svg) · [Cleanup before](cleanup-before.svg) · [Saved cleanup](cleanup.svg). Synthetic examples are GPL-3.0-or-later.

[![Offset preview](offset-preview-normal.png)](offset-preview-normal.png)

[![Narrow crossing cleanup](cleanup-preview-narrow.png)](cleanup-preview-narrow.png)
