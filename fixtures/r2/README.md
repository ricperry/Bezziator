# Original R2 runtime fixtures

Original Bezziator fixtures authored 2026-10-21/22, GPL-3.0-or-later under [LICENSE](../../LICENSE). No upstream artwork was copied. Inline Rust fixtures have the same original provenance. These are controlled test documents, not Inkscape-generated metadata or proof of host interoperability.

| Fixture | Purpose |
| --- | --- |
| `edit-workflow.svg` | Cubic controls, compound evenodd hole, transformed group, visibility/lock guards and opaque foreign metadata; native selection, transforms and text-focus checks. |
| `root-transform.svg` | Nonzero viewBox, root/group transforms, red/blue/half-alpha channels; compare typed overlays against actual CPU pixels without rewriting source. |
| `proportional.svg` | Three connected collinear anchors plus a coincident disconnected subpath; ordinary/connected Move/Rotate/negative Scale and influence boundaries. |

The private runtime uses copies. Diagnostics write only explicitly selected evidence directories. Screenshots and versioned workflow results are retained in [R2 evidence](../../docs/evidence/r2/checks.md). No root artwork is used or modified.
