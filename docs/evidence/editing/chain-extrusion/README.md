# Chain strips and node lines

In Edit Mode, select nodes, curves or subpaths and use F3 or the Topology inspector:

- **Extrude Selected Chains** creates a closed strip for each connected run: a fixed forward rail, reversed moving rail and straight Vector end connectors. Selected segments contribute only their own edges; explicitly selected node pairs can induce edges. Singleton runs become lines. Complete selected cycles retain two complete opposite-orientation closed contours, including the seam.
- **Extrude Nodes as Lines** creates one independent straight Vector line per deduplicated node/owned endpoint, even for adjacent nodes or a single node.

Chain rails currently require line/cubic geometry; quadratic/arc rails reject without implicit conversion, while node lines use anchor positions. Covered handles are accepted; uncovered handles/Object refs reject. New open rail corners use facing Free / connector Vector modes to preserve copied curves; interiors retain their modes. Original SVG/style/transform context stays intact. Overlaps and crossings are possible and follow SVG fill rules: this is contour construction, with no Boolean cleanup.

Move only the new rail/tips using pointer or numeric components, axes, snap and precision. Source and bases stay fixed. Proportional influence and G/Shift+G constraints are unavailable for this construction capture; normal settings are retained. Enter/LMB confirms one edit, including zero Move; Esc/RMB restores the capture. Undo/redo and native Save checkpoints remain ordinary. Narrow Settings uses its existing scroller and returns to canvas on invocation.

Format, **241 tests**, strict Clippy and build pass. Private Sway checks covered F3/inspector, fixed bases, G/numeric retention, cancel/zero/history and actual Save/reopen preserving IDs/modes/geometry. Light 1440×1000 and dark18pt 600×800 were inspected. All four apps exited normally; owned helpers and private sockets were verified absent. Remaining topology/refinement/utilities/tracing/import work and full-goal acceptance remain open.

[Before](before.svg) · [Saved chains](chains.svg) · [Saved lines](lines.svg). Synthetic fixtures/examples are GPL-3.0-or-later.

[![Chain construction](chains-result.png)](chains-result.png)

[![Narrow node-line construction](lines-result.png)](lines-result.png)
