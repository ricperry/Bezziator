# Geometry

Bezziator stores editable SVG paths as ordered cubic Bezier nodes. Each node owns one anchor position, an incoming handle vector, an outgoing handle vector, per-handle behavior, and a node-level pair constraint.

## Coordinates

- Page-space pixels are the canonical document coordinate system.
- Viewport conversion lives in `src/editor/viewport.ts`.
- Handle vectors are stored relative to their anchor.
- A handle endpoint in page space is `node.position + node.handleIn` or `node.position + node.handleOut`.
- SVG export emits document coordinates; viewport, selection, and editor metadata are not exported.
- Segment sub-mode placement points are page-space points; future snapping can adjust those placement points before the editor stores them.

## Path And Node Model

- A path is an ordered node list plus `closed`, `fill`, `stroke`, and `strokeWidth`.
- A segment is represented by a start node and the next node in path order.
- Open paths have first and last endpoint nodes.
- Closed paths connect the final node back to the first node.
- Imported straight lines are still stored as cubic-capable nodes with Vector handles.

## Handle Behavior

Each incoming and outgoing handle has one behavior:

- `free`: preserve the current handle vector unless the user or a utility edits it.
- `vector`: represent a straight segment with canonical one-third chord handles when recomputed.
- `auto`: derive smooth handles from neighboring anchors when recomputed.

Manual direct editing of a `vector` or `auto` handle converts only that edited handle to `free`.

## Node Pair Constraint

The node-level pair constraint controls how incoming and outgoing handles relate when a single handle is adjusted:

- `independent`: handles can move independently. This is the Free node type.
- `smooth`: handles stay collinear while preserving each side's current magnitude.
- `symmetrical`: handles stay collinear and mirrored with equal magnitude.

When a transform changes both handles of a Smooth or Symmetrical node and the result no longer satisfies the constraint, the node is converted to Free and a status warning reports how many nodes changed.

## Node Types

The `V` node type menu applies these model changes to selected nodes:

- Free: both handles become `free`; pair constraint becomes `independent`.
- Vector: relevant handles become `vector`; pair constraint becomes `independent`.
- Smooth: handles become `free`; pair constraint becomes `smooth`.
- Symmetrical: handles become `free`; pair constraint becomes `symmetrical`.
- Auto-smooth: relevant handles become `auto`; pair constraint becomes `smooth`.

For endpoint nodes, type conversion modifies the dangling handle when possible and preserves the connected handle so the existing curve segment does not unexpectedly change.

## Selection Geometry

- Paths, segments, anchors, incoming handles, and outgoing handles are separate selectable refs.
- When only anchors are selected, Move, Scale, and Rotate include those nodes' handles by default.
- When handles are selected directly, operations affect the handle endpoint and may convert edited handles to Free.
- A zero-length handle shares its node's position. Clicking that position selects the node first, then repeated clicks cycle through coincident incoming and outgoing handles.

## Pivots

Transforms can use these pivot modes:

- Median: average of selected control points.
- Bounds: center of the selected control-point bounding box.
- Active: active selection ref's control point.
- Individual: each selected item's own origin.
- Page Center: center of the document page.
- 2D Cursor: current cursor location.

Selection overlays draw the selection bounds plus faint lines from selected items to the active pivot points.

## Transform Geometry

- Move applies page-space delta and supports X/Y axis constraints.
- Scale uses a signed projection from the transform start vector to the current pointer vector, so scale can pass through zero and continue into negative values.
- Rotate uses the pointer angle around the selected pivot.
- Proportional editing currently affects Move for selected anchors, using connected path distance and the configured radius.
- During handle dragging or handle Move, `I` locks the original handle angle and changes only magnitude.
- Segment sub-mode construction creates normal editable path nodes in Edit Mode. Endpoint placement adds the segment endpoint, start-handle placement edits the segment start node's outgoing-side handle, and end-handle placement edits the segment end node's incoming-side handle. When prepending to an open path, the corresponding incoming/outgoing sides are reversed to preserve path order.

## Reference Image Geometry

- Reference images store opacity separately from geometric transforms.
- Reference image position is the image center in page-space pixels.
- Reference image scale is uniform and preserves the source aspect ratio.
- Reference image rotation is stored in radians around the image center.
- Background adjustment mode previews Move, Scale, and Rotate from captured starting image metadata and commits one undo entry on confirmation.

## Topology Geometry

- Endpoint extrusion duplicates an open endpoint in place, creates a zero-length connecting segment, and moves the new node with the cursor until confirmed.
- Multi-node extrusion splits selected nodes into connected chains. Chains with two or more connected nodes become closed extrusion strips; disconnected singleton nodes become separate straight line paths from the stationary duplicate to the moved duplicate.
- Inset targets either selected segments or exactly one closed path. Segment selections may come from open or closed paths and are duplicated as open curve extracts before offset preview.
- For node, handle, or whole-path selections, Inset chooses the owning path and requires it to be closed; open paths warn and do not change geometry.
- Inset/outset samples the rendered cubic segments, computes a curve normal at each sample, and moves each sample by the offset amount. Positive offset moves outward for closed paths and to the right side of open segment direction; negative offset moves the opposite direction.
- The result is a new editable approximation path and may contain more nodes than the source path. Generated samples become auto-smooth nodes, while preserved corners and dissolved crossings become Vector/Free corner nodes.
- When Dissolve crossings is enabled, the sampled offset path is scanned for self-intersections during live preview. The first local loop is collapsed to a single corner at the current intersection point, and the process repeats until sampled self-crossings are removed or the path can no longer be reduced safely.
- Concave regions may still produce approximate joins because this is not a Boolean or exact Bezier offset engine. Later work can add stronger clipping, join policies, and cubic refitting to reduce node count.
- Deleting a selected handle collapses that handle vector to zero and does not change the node type.
- Deleting nodes or segments removes topology and may split paths.
- `F` closes an open path from one selected endpoint, or joins two selected endpoints from different open paths.
- Joined endpoint segments preserve nonzero outgoing/connecting handles; they become straight Vector segments only when both connecting handles are zero.
- `M` merges selected nodes at their median.
- `B` breaks an open or closed path at the selected node or segment.

## Import And Export

Imported path data is normalized into app-owned cubic nodes. The importer handles absolute and relative `M`, `L`, `H`, `V`, `C`, `S`, `Q`, `T`, `A`, and `Z` commands. Quadratic curves and arcs are converted to cubic Bezier segments.

Export emits absolute `M`, `L`, `C`, and `Z` commands. Segments whose connecting handles are both Vector export as `L`; other segments export as `C`.
