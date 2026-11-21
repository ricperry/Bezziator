# Connect endpoints and merge nodes

In Edit Mode, select node anchors and use F3 or the Topology inspector. Their covered handles add no targets.

- **F — Connect / Join Endpoints** needs exactly two open endpoints. A selected active endpoint owns the result; otherwise source order chooses. One component closes with a straight edge without welding; different line/cubic components orient and concatenate. Old document-space points/used controls and untouched compound subpaths stay intact.
- **M — Merge…** opens a Cancel-first menu; default Enter or Escape leaves the document unchanged. **Merge Nodes at Mean** also runs directly from F3/inspector. It merges every subpath group with at least two selected nodes, including nonadjacent nodes, at their document-space arithmetic mean. Active ID survives per group, otherwise stable-lowest ID. Merged controls become Free; retained Free controls stay fixed and generated neighbors regenerate. Singleton groups stay unchanged.
- **Dissolve Selected Nodes (Refit)** uses the existing node-delete tolerance: 0 means max(0.01u, 10% of affected span length); positive values set document-unit tolerance. Final deviation is a bidirectional sampled estimate, not certified. Unsuitable fits reject unchanged.

Cross-object joins require the same SVG parent and compatible attributes/solid styles. They adopt recipient stroke scaling/compositing, so preserved geometry does not promise identical stroke appearance under different transforms. Resource/effect/reference conflicts or unmappable opaque metadata reject atomically. Native fields retain text Cut/Delete/undo/Tab; Ctrl+X Dissolve and Alt+C remain deferred.

Format, **279 tests**, strict Clippy and build pass. Private Sway checks covered light1440×1000 joins/guards, physical handle visibility, dark18pt600×800 four-group Mean/menu/native text, Dissolve success/rejection, exact undo/redo/checkpoints and actual Save/reopen retaining authored IDs/modes/geometry. All four apps exited normally; owned helpers and private sockets were verified absent. The full remaining editing matrix stays open.

[Join before](before-join.svg) · [Saved join](join.svg) · [Merge before](before-merge.svg) · [Saved merge](merge.svg). Synthetic examples are GPL-3.0-or-later.

[![Endpoint join](join-result.png)](join-result.png)

[![Narrow Merge menu](merge-menu-narrow.png)](merge-menu-narrow.png)
