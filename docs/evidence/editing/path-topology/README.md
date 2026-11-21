# Delete, collapse, open/close and reverse

Select paths or Edit elements and use F3, the Topology inspector, or idle canvas **X/Delete**. The delete menu starts with **Cancel**; Escape or Enter on the default Cancel dismisses it unchanged. X remains a Move axis; native fields retain Delete/Backspace/Cut and text undo.

- **Delete Selection** respects selected ownership: objects/subpaths, then edge cuts/node removal, then remaining handles. **Delete Owning Paths** removes entire SVG path objects. **Delete Segments** cuts every selected edge and retains singleton components.
- **Delete Nodes (Refit)** reconnects surviving nodes using line/cubic fitting. Configure tolerance first: **0 = auto**, max(0.01 document units, 10% of affected span length); positive values set document-unit tolerance. The reported bidirectional sampled fit estimate is checked after handle constraints/collapse, not certified. Unsupported quadratic/arc fitting or a failed tolerance/work/constraint check changes nothing.
- **Collapse Handles** collapses actual controls with native manual-mode/pair behavior; repeating an unchanged collapse adds no history.
- **Open at Seam** retains every edge using a copied seam endpoint. **Close Subpaths** adds a straight seam or welds compatible coincident endpoints, preserving used controls and opaque extras. Alt+C remains deferred.
- **Reverse Subpaths** reverses all targeted owners; physical incoming/outgoing selection, active, hide and focus sides follow the controls.

Format, **266 tests**, strict Clippy and build pass. Private Sway checks covered light 1440×1000 and dark18pt 600×800, transformed compound edits, cancel/no-op, one-entry undo/redo, native text, Settings/menu and actual Save/reopen. Authored modes/IDs/geometry persisted; untouched plain paths retain XML IDs but can receive new transient internal refs on fresh Open. Existing source/reference guards remain. All six apps exited normally; owned helpers and private sockets were verified absent. The full remaining editing matrix is open.

[Before](before.svg) · [Node refit](nodes.svg) · [Segment cuts](segments.svg) · [Path removal](paths.svg). Synthetic examples are GPL-3.0-or-later.

[![Reopened node refit](node-refit-reopened.png)](node-refit-reopened.png)

[![Narrow Delete menu](delete-menu-narrow.png)](delete-menu-narrow.png)
