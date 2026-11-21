# Handle utilities

Enter Edit Mode, select actual cubic handles, and choose a command in **Handles**, V, the menu or F3:

- **Match Handle Angle:** the selected active handle supplies direction; target lengths stay unchanged.
- **Match Handle Length:** the selected active handle supplies length; target directions stay unchanged.
- **Rotate Handles 15°:** rotates selected rays positively in document/SVG space about their own fixed anchors; no active driver needed.

Undefined directions or conflicting pair constraints leave the edit unchanged. Repeating an already-satisfied match creates no history.

[Before SVG](before.svg) · [After native Save](after.svg). These are original synthetic project fixtures/derived output, GPL-3.0-or-later; no personal artwork.

Format, 144 tests, strict Clippy and build pass. The unchanged native build passed inspector/F3 matching and rotation on two Free handles from separate paths, no-op repetition, preserved anchors/opposite Free controls/payload/selection, three undoable edits, actual Save, exact three-step Undo/Redo and clean saved checkpoint. A second app cold-reopened the saved SVG and matched length without another edit.

Parent-owned private software Wayland checks covered 1440×1000 light/default and 600×800 dark18pt, plus the imported-controls expander. Two apps naturally exited0; same-host-namespace checks found all owned helpers/sockets gone. This is scoped native evidence, not generic desktop, human or full-goal acceptance. Detailed logs remain in ignored target output.

<a href="two-handles-selected.png"><img src="two-handles-selected.png" width="280" alt="Two outgoing handles selected" /></a>
<a href="matched-length.png"><img src="matched-length.png" width="280" alt="Matched handle lengths" /></a>
<a href="rotated-15.png"><img src="rotated-15.png" width="280" alt="Handles rotated 15 degrees" /></a>
<a href="dark-utilities-visible.png"><img src="dark-utilities-visible.png" width="280" alt="Utilities in dark narrow Settings" /></a>
