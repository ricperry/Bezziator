# Interaction Model

Bezziator uses a canvas-focused, Blender-like workflow with Object Mode for whole paths and Edit Mode for path control elements.

## Modes

- Object Mode selects and transforms whole paths; node markers and handles are hidden.
- Edit Mode selects and transforms segments, nodes, incoming handles, and outgoing handles.
- Segment sub-mode creates Bezier paths through discrete endpoint, segment-start-handle, and segment-end-handle click phases.
- Background adjustment mode routes Move, Scale, and Rotate to the loaded reference image while preserving normal path selection state.
- `Tab` toggles between Object Mode and Edit Mode and clears the current selection.
- Entering Edit Mode from Object Mode activates only selected paths. If no path is selected, Edit Mode starts with no active path; existing objects remain visible but their nodes and handles are hidden and non-editable.

## Canvas Navigation

- Mouse wheel zooms around the pointer.
- Middle-drag or `Alt` + drag pans the workspace.
- The page bounds, 2D cursor, proportional radius, reference image, selected segment highlight, and selection overlays are drawn in the workspace.
- The settings panel has a draggable splitter and keyboard resizing with `ArrowLeft` / `ArrowRight` when the splitter is focused.

## Selection

- Click selects the hit path, segment, node, or handle.
- `Shift` + click toggles/adds to the current selection.
- Empty-space drag in Edit Mode starts box selection.
- `Shift` + box-select adds to the current selection.
- Handles are selected independently from their nodes.
- Zero-length handles are coincident with their node: the first click selects the node, then repeated clicks cycle through incoming handle, outgoing handle, and back to the node.

## Visual Feedback

- Selected segments draw with a highlighted curve overlay.
- Selected groups draw a dashed bounding box.
- Pivot lines connect selected refs to the current transform pivot or to each selected ref's own pivot in Individual mode.
- Node markers are square for aligned nodes and same-sized diamond markers for Free or Vector nodes.
- Handle markers remain round; unselected handles are dimmed in Edit Mode.
- The hints overlay shows mode, active tool, operation, modal values, pivot, cursor, selection counts, bounds, active item, zoom, and status.

## Modal Transforms

- `G` starts Move.
- `S` starts Scale.
- `R` starts Rotate.
- `X` or `Y` constrains an active transform to one axis.
- `Enter` confirms the transform.
- `Escape` cancels the transform.
- Left click during a modal operation confirms it.
- Modal previews are recalculated from captured starting geometry and commit one undo entry on confirmation.

Move, Scale, and Rotate operate on selected paths, segments, nodes, and handles. If the selection contains only nodes, the nodes' handles transform with them by default.

In background adjustment mode, `G`, `S`, and `R` operate on the reference image instead of paths or controls. Move changes image position, Scale changes uniform image scale, and Rotate changes image rotation around the image center. `Escape` cancels an active background transform; pressing `Escape` again exits background adjustment mode.

## Segment Sub-Mode

- `P` enters Edit Mode if needed and activates Segment sub-mode.
- From Object Mode, selected paths become the Edit scope; with no selected paths, no existing paths enter the Edit scope.
- If exactly one open-path endpoint node is selected, Segment sub-mode continues that path from the selected endpoint; otherwise the first click starts a new path.
- The first click places the starting node.
- Each ordinary segment then uses three clicks: endpoint position, segment start-handle endpoint, and segment end-handle endpoint.
- The node-position phase draws a dashed preview line from the previous segment endpoint to the pointer.
- Segment start and end handles are stored independently unless later node-type edits impose constraints.
- `Enter` completes the current path using confirmed geometry. During handle phases, unconfirmed handle previews are discarded and the relevant handle remains zero-length unless already confirmed.
- `Escape` cancels the in-progress Segment path and restores the document from before the sub-mode began.
- `Ctrl+Z` and `Ctrl+Shift+Z` use normal undo/redo while preserving the matching Segment construction phase.
- Clicking the starting node during node-position phase starts closure; the original starting node is reused, the closing segment remains visible while its start/end handles are placed, and completion returns to normal Edit Mode.

## Handle-Specific Interaction

- Dragging a handle starts a Move modal on that handle endpoint.
- During handle movement, `I` preserves the original handle angle and changes only magnitude.
- Editing a Vector or Auto handle converts only that edited handle to Free.
- If transformed handles break a Smooth or Symmetrical node constraint, the node converts to Free and the status message reports the conversion count.

## Node Type Menu

`V` opens the node type menu when one or more nodes are selected. The menu can set selected nodes to:

- Free
- Vector
- Smooth
- Symmetrical
- Auto-smooth

Endpoint node conversion preserves the connected handle and adjusts the dangling handle when a type requires handle alignment.

## 2D Cursor

- `Shift+S` opens the 2D cursor menu.
- Page origin places the cursor at `0, 0`.
- Page center places the cursor at the center of the document page.
- Active object places the cursor at the active ref's control point.
- Free placement changes the active tool to cursor placement; the next canvas click drops the cursor.
- `Shift` + right click places the 2D cursor directly.

## Topology Commands

- `E` extrudes selected geometry. Connected node chains create closed extrusion strips; disconnected selected nodes create separate straight line extrusions. With a single open endpoint selected, it extends the existing curve from that endpoint.
- `I` in Edit Mode duplicates selected segments as offsettable open curve extracts, or chooses the selected closed path / path containing a selected node or handle. If a node or handle implies an open path, it warns without changing geometry.
- `Delete` or `X` deletes the current selection. If only handles are selected, the handle vectors collapse to zero instead of removing the handles.
- `F` closes a selected open path or fills/joins two selected endpoints from different open paths.
- `M` merges selected nodes at their median.
- `B` breaks the selected node or segment.

## Side Panel Actions

- Pivot selection: Median, Bounds, Active, Individual, Page, and Cursor.
- Proportional Move toggle and radius control.
- Alignment/distribution: Align X/Y, Space X/Y, Random X/Y.
- Path tools: Add shape path (line, triangle, square, circle), Subdivide selected segment, Simplify, toggle Dissolve crossings for Inset/Outset, select incoming handles, select outgoing handles, select every other outgoing handle.
- Handle tools: Match angle, Match length, Rotate selected handles by 15 degrees.
- Reference image tools: load image, adjust opacity, enter background adjustment mode, and remove image.
- SVG tools: import path data or a `<path>` element, copy path XML, copy `d`, and download an SVG document.
