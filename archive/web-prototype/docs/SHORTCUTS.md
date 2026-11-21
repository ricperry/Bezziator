# Shortcuts

Keyboard shortcuts are handled while the canvas has focus unless a popup or modal operation is active. `Ctrl+S` is handled globally so it saves the working document instead of the browser page.

| Shortcut | Mode / Context | Action |
| --- | --- | --- |
| `Tab` | Any canvas mode | Toggle Object Mode / Edit Mode; Object-to-Edit activates only selected paths |
| `Ctrl+S` | Any app focus | Save a `.bezvg` working document with document state and undo/redo history |
| `Ctrl+Z` | Any canvas mode | Undo |
| `Ctrl+Shift+Z` | Any canvas mode | Redo |
| `A` | Current mode | Select all selectable items for the current mode |
| `Alt+A` | Current mode | Deselect all |
| `N` | Any canvas mode | Toggle the hints overlay |
| `O` | Any canvas mode | Toggle proportional editing |
| `P` | Any canvas mode, no modal operation | Enter Edit Mode if needed and activate Segment sub-mode |
| `G` | Object Mode or Edit Mode | Start move transform for the current selection |
| `S` | Object Mode or Edit Mode | Start scale transform for the current selection |
| `R` | Object Mode or Edit Mode | Start rotate transform for the current selection |
| `L` | Object Mode or Edit Mode, path(s) selected | Start simplification preview |
| `G` | Move transform of handle(s) | Toggle free movement / original-angle length editing |
| `Shift+G` | Move transform of handle(s) | Toggle free movement / original-length angle editing |
| `G` | Move transform of node(s) | Toggle free movement / slide along existing curve |
| `Shift+G` | Move transform of node(s) | Toggle free movement / local-normal movement |
| `G` | Background adjustment mode | Start reference image move transform |
| `S` | Background adjustment mode | Start reference image uniform scale transform |
| `R` | Background adjustment mode | Start reference image rotation transform around the image center |
| `Ctrl+R` | Edit Mode, segment(s) or adjacent nodes selected | Start subdivision preview with one new node per segment |
| Number, `-`, `.`, `Backspace` | Scale transform | Enter or edit an exact scale multiplier |
| `X` | Modal transform | Constrain the transform to X |
| `Y` | Modal transform | Constrain the transform to Y |
| `I` | Modal move with handles selected | Preserve each selected handle's original angle and change only magnitude |
| `Enter` | Modal transform, endpoint extrusion, or subdivision preview | Confirm the operation as one undo entry |
| `Escape` | Modal transform, endpoint extrusion, or subdivision preview | Cancel the operation |
| `Enter` | Segment sub-mode | Complete the in-progress Segment path and return to normal Edit Mode |
| `Escape` | Segment sub-mode | Cancel the in-progress Segment path and return to normal Edit Mode |
| `Ctrl+Z` | Segment sub-mode | Undo the last confirmed Segment step through normal undo |
| `Ctrl+Shift+Z` | Segment sub-mode | Redo the last undone Segment step through normal redo |
| `Escape` | Background adjustment mode, no active transform | Exit background adjustment mode |
| `V` | Node selection | Open the node type menu: Free, Vector, Smooth, Symmetrical, Auto-smooth |
| `E` | Edit Mode, nodes selected | Extrude selected nodes; connected chains create closed strips, disconnected nodes create straight line extrusions, and a single open endpoint extends the existing curve |
| `I` | Edit Mode, selected segments or one closed path/control selection | Duplicate the target geometry and start inset/outset preview |
| `Delete` | Object Mode or Edit Mode | Delete the current selection |
| `X` | Object Mode or Edit Mode, no modal operation | Delete the current selection; selected handles collapse to zero magnitude instead of being removed |
| `F` | Edit Mode | Close the selected open path, or fill/join two selected endpoint nodes with a segment |
| `M` | Edit Mode, nodes selected | Merge selected nodes at their median |
| `B` | Edit Mode, node or segment selected | Break the path at the selected node or segment |
| `Shift+S` | Any canvas mode | Open the 2D cursor menu |
| `Escape` | Node type or 2D cursor popup | Close the popup |
| `ArrowLeft` | Settings/workspace splitter focused | Decrease settings panel width |
| `ArrowRight` | Settings/workspace splitter focused | Increase settings panel width |

## 2D Cursor Menu

`Shift+S` opens these placement actions:

- Page origin
- Page center
- Active object
- Free placement

## Mouse Modifiers

- `Shift` + click: add to or toggle the clicked selection.
- `Ctrl` + click a node: select the shortest anchor path from the active selected node to the clicked node; the clicked node becomes active for the next range selection.
- `Shift` + drag: box-select additively in Edit Mode.
- Dragging nodes, handles, or segments starts only after a small movement or short hold threshold, so minor click movement still selects.
- Drag a visible curve segment in Edit Mode to reshape the segment handles without moving endpoint nodes.
- Repeated click on a node with zero-length handles: cycle node, incoming handle, outgoing handle.
- Left click during a modal transform or endpoint extrusion: confirm the operation.
- Mouse wheel during subdivision preview: adjust the number of new nodes per subdivided segment.
- Left click during subdivision preview: confirm the subdivision as one undo entry.
- Segment sub-mode clicks place the start node, segment endpoint, segment start handle, and segment end handle in discrete phases.
- Segment sub-mode shows a dashed preview line from the previous node to the pointer during node-position phase.
- Segment sub-mode click on the starting node during node-position phase closes the path without duplicating the start node.
- `Alt` + drag or middle mouse drag: pan the workspace.
- `Shift` + right click: place the 2D cursor directly.
