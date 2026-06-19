# Bezziator - a web-based SVG editor inspired by Blender's mesh and curve editing workflow

A browser-based SVG path editor with a Blender-inspired editing workflow.

## Implementation status

This file is the original product and engineering specification. The current implementation has progressed beyond the initial vertical slice and now includes object/edit selection, modal transforms, pivot modes, proportional Move, node type conversion, endpoint extension, connected-chain extrusion, disconnected-node line extrusion, closed-path inset/outset, delete/collapse, close/fill/join, merge, break, alignment/distribution, handle utilities, SVG import/export, reference images, a hints overlay, zero-handle click cycling, and a resizable settings panel.

For current user-facing and architecture documentation, see:

- `README.md`
- `docs/ARCHITECTURE.md`
- `docs/GEOMETRY.md`
- `docs/INTERACTION_MODEL.md`
- `docs/SHORTCUTS.md`
- `docs/ROADMAP.md`

## Project goal

Build a focused 2D cubic Bézier path editor for creating clean SVG geometry. This is not intended to replace Inkscape. Its purpose is to provide Blender-like object/edit modes, modal transformations, selectable Bézier handles, configurable transform pivots, proportional editing, and mesh-inspired path operations, then export clean SVG path XML that can be copied into Inkscape.

Keep the application deliberately narrow:

- SVG path editing only
- Cubic Bézier geometry
- Optional raster reference image
- Blender-style keyboard workflow
- Clean SVG import and export
- No text tools
- No filters
- No gradients
- No masks
- No clipping paths
- No general page-layout or illustration system

Use the working project name **Bezziator** unless the existing folder name indicates otherwise.

---

## Technology

Use:

- TypeScript
- React
- Vite
- Paper.js for canvas rendering, Bézier display, basic path support, and hit testing
- Vitest for unit tests
- Plain CSS or CSS modules
- No large UI framework unless clearly justified

Keep geometry, document, selection, command, and undo logic independent of React and Paper.js wherever practical. Paper.js should primarily handle display, pointer interaction, and basic curve services. Core geometry operations must be testable as pure TypeScript functions.

The initial target is a local browser application. Structure the project so it could later be packaged with Tauri, but do not add Tauri now.

---

## Development approach

Do not attempt every requested feature immediately.

First:

1. Inspect this specification.
2. Create concise architecture and interaction documents.
3. Scaffold the application.
4. Implement a small but functional vertical slice.
5. Add automated tests for geometry and transformation behavior.
6. Document later implementation stages.

Prefer a small working editor over a broad nonfunctional interface. Do not add placeholder controls for future tools unless clearly marked as unavailable.

Make sensible implementation decisions without stopping for minor questions. Record important assumptions in the documentation. Ask only when a decision would fundamentally change the architecture or required behavior.

---

# Architecture

## Application-owned document model

Do not use the SVG DOM or Paper.js objects as the source of truth. Maintain an application-owned model and derive the rendered scene from it.

Suggested core types:

```ts
type Vec2 = {
  x: number;
  y: number;
};

type HandleBehavior =
  | "free"
  | "vector"
  | "auto";

type HandlePairConstraint =
  | "independent"
  | "smooth"
  | "symmetrical";

type PathNode = {
  id: string;
  position: Vec2;

  // Stored relative to position.
  handleIn: Vec2;
  handleOut: Vec2;

  // Incoming and outgoing handles may behave differently.
  handleInBehavior: HandleBehavior;
  handleOutBehavior: HandleBehavior;

  // Defines the relationship between the two handles when both exist.
  pairConstraint: HandlePairConstraint;
};

type EditablePath = {
  id: string;
  nodes: PathNode[];
  closed: boolean;
  fill: string;
  stroke: string;
  strokeWidth: number;
};
```

This suggested model may be refined, but preserve these capabilities:

- incoming and outgoing handles can have different behaviors,
- handles are stored relative to their anchors,
- Smooth and Symmetrical are relationships between the two handles,
- stable IDs exist for paths, nodes, segments, anchors, and handles.

Do not store transient UI selection inside the persistent geometry if a separate selection model produces cleaner undo and serialization behavior.

## Selection model

Treat these as independently selectable element types:

- path object,
- path segment,
- anchor,
- incoming handle,
- outgoing handle.

Track selection separately from geometry where practical.

Suggested concepts:

```ts
type ControlElementRef =
  | { kind: "path"; pathId: string }
  | { kind: "segment"; pathId: string; startNodeId: string }
  | { kind: "anchor"; pathId: string; nodeId: string }
  | { kind: "handle-in"; pathId: string; nodeId: string }
  | { kind: "handle-out"; pathId: string; nodeId: string };

type SelectionState = {
  selected: Set<string>;
  active: ControlElementRef | null;
};
```

The exact representation is flexible, but the editor must support mixed selections and an independently tracked active element.

## Application state

Maintain state for:

- paths,
- object selection,
- segment selection,
- anchor selection,
- handle selection,
- active element,
- editor mode,
- active tool,
- active modal operation,
- transform pivot mode,
- 2D cursor position,
- proportional-editing settings,
- viewport transform,
- background reference image,
- undo and redo history.

Centralize coordinate conversion among:

- screen space,
- viewport/project space,
- page space,
- path/object space.

---

# SVG import and export

## Internal normalization

Normalize imported geometry to explicit absolute commands equivalent to:

- `M`
- `L`
- `C`
- `Z`

Convert:

- relative commands,
- shorthand commands,
- horizontal and vertical lines,
- quadratic curves,
- smooth quadratic and cubic commands,
- elliptical arcs,

into the internal cubic Bézier representation.

Preserve open versus closed paths.

## Export

Support:

1. Copy a complete `<path>` element.
2. Copy only the `d` attribute.
3. Download a minimal valid SVG document.

Export explicit absolute coordinates using only:

- `M`
- `L`
- `C`
- `Z`

Do not export:

- editor metadata,
- selection state,
- reference images,
- viewport state,
- debugging geometry.

Avoid unnecessary decimal precision while maintaining geometric fidelity.

---

# Editor modes

## Object Mode

Used to:

- select complete paths,
- move paths,
- scale paths,
- rotate paths,
- duplicate paths,
- delete paths.

Use `Tab` to enter or leave Edit Mode.

## Edit Mode

Used to:

- select anchors,
- select handles,
- select segments,
- directly edit handles,
- perform path topology operations,
- change handle behavior and pair constraints,
- perform modal transforms on mixed control-point selections.

Display clearly:

- anchors,
- handle lines,
- handle endpoints,
- selected segments,
- active element,
- transform pivot,
- 2D cursor,
- proportional-edit radius,
- path direction when relevant.

---

# Modal transformation system

Implement transformations as Blender-style modal operations rather than ordinary drag-only actions.

A modal operation must:

1. Capture all relevant starting geometry.
2. Preview results from the captured starting state.
3. Never accumulate preview transformations frame by frame.
4. Allow numerical input where practical.
5. Support axis constraints where relevant.
6. Confirm with left click or Enter.
7. Cancel with right click or Escape.
8. Restore the exact starting state when cancelled.
9. Create exactly one undo entry when confirmed.
10. Create no undo entry when cancelled.

Initial transform shortcuts:

- `G`: move
- `S`: scale
- `R`: rotate
- `X`: constrain to X during a transform
- `Y`: constrain to Y during a transform
- `Shift+D`: duplicate
- `Delete` or context-sensitive `X`: delete
- `A`: select all relevant elements
- `Alt+A`: deselect all
- `B`: box select
- `O`: toggle proportional editing
- `Shift+S`: pivot/cursor menu
- `Alt+S`: Shrink/Fatten
- `E`: Extrude
- `I`: Inset
- `Ctrl+B`: Bevel
- `K`: Knife
- `G`, then `G`: Node Slide
- `V`: compact handle-mode menu
- `Ctrl+Z`: undo
- `Ctrl+Shift+Z`: redo
- `Home`: frame all
- Numpad `.` or another documented alternative: frame selection

Do not hijack browser shortcuts globally. Prevent browser defaults only while the editor canvas has focus and the command is relevant.

---

# Transform pivots

Support:

- selection median,
- selection bounding-box center,
- active element,
- individual origins,
- page center,
- 2D cursor.

Show the current pivot with an on-canvas marker.

Use `Shift+Right Click` to place the 2D cursor initially unless browser behavior makes that impractical.

## Pivot behavior for handles

For handle-only selections:

- Selection Median uses selected handle endpoints.
- Bounding-Box Center uses selected handle endpoints.
- Active Element uses the active handle endpoint.
- Individual Origins rotates or scales each selected handle around its own anchor.
- Page Center uses the SVG page center.
- 2D Cursor uses the cursor position.

For mixed anchor-and-handle selections, calculate the selected world-space control points first, then apply the requested pivot rule consistently.

Individual Origins is essential. It must allow multiple handles to rotate or scale around their respective anchors by the same amount.

---

# Anchors, handles, and handle modes

Each node contains:

- one anchor,
- one incoming handle,
- one outgoing handle.

Anchors and handles are independently selectable. Selecting an anchor must not automatically select its handles.

Handle positions are stored as vectors relative to the anchor.

## Free

- The incoming and outgoing handles can be positioned independently.
- Moving, rotating, or scaling one Free handle does not affect the other unless the node has a Smooth or Symmetrical pair constraint.
- Handle angles and lengths are otherwise unconstrained.
- A Free configuration may form a smooth curve, an asymmetric curve, or a cusp.
- Converting a handle to Free preserves its current endpoint.
- Manually editing a Vector or Auto handle converts that handle to Free.

## Vector

- A Vector handle points directly toward its adjacent anchor.
- Its length is chosen so the corresponding cubic Bézier segment is represented as an exact straight line.
- Incoming and outgoing handles are independent; either side may be Vector without requiring the other side to be Vector.
- A node with two Vector handles may form a sharp corner.
- Manually editing a Vector handle converts that handle to Free.

For a segment from anchor `P0` to anchor `P1`, use canonical one-third chord handles:

```ts
P0.handleOut = scale(subtract(P1, P0), 1 / 3);
P1.handleIn = scale(subtract(P0, P1), 1 / 3);
```

These are relative vectors.

## Smooth

- The incoming and outgoing handles remain collinear through the anchor.
- Their lengths remain independent.
- Editing one handle updates the direction of the opposite handle while preserving the opposite handle's length.
- Smooth is a relationship between the two handles, not an individual handle behavior.

## Symmetrical

- The incoming and outgoing handles remain collinear through the anchor.
- Their lengths remain equal.
- Editing one handle mirrors the opposite handle across the anchor.
- Symmetrical is a relationship between the two handles.

## Auto-smooth

- Auto handles are calculated from adjacent anchors.
- Moving the node or either neighboring node recomputes the automatic handle.
- Manually editing an Auto handle converts that handle to Free.
- Automatic reconstruction should avoid unnecessary overshoot where practical.
- Open-path endpoints require explicit documented behavior, such as a one-sided tangent or collapsed unavailable handle.

Changing behavior or constraint should preserve the current curve as reasonably as possible, except where the requested mode inherently recalculates geometry.

Use `V` to open a compact contextual menu for:

- Free,
- Vector,
- Smooth,
- Symmetrical,
- Auto-smooth.

The menu must apply appropriately based on whether anchors, one handle, or both handles are selected. Document the contextual rules.

---

# Anchor and handle selection

The editor must support:

- selecting an anchor without selecting either handle,
- selecting either handle without selecting its anchor,
- selecting both handles without selecting the anchor,
- mixed selections containing anchors and handles from multiple nodes,
- Shift-click additive and subtractive selection,
- box selection of anchors and handles,
- independently tracked active anchor or handle.

## Handle visibility

Show a node's handles when:

- its anchor is selected,
- either handle is selected,
- the node or handle is active,
- a handle is hovered,
- Show All Handles is enabled.

A currently hidden handle should become discoverable through hover hit testing within a reasonable zoom-independent screen-space tolerance.

Vector handles must remain displayable even though their segments are straight.

---

# Transforming handles

Selected handles participate in the same modal transform system as anchors.

Support:

- `G`: move selected handle endpoints,
- `S`: scale selected handle endpoints,
- `R`: rotate selected handle endpoints,
- pivot selection,
- axis constraints where meaningful,
- numerical entry,
- confirm,
- cancel,
- undo and redo.

For a relative handle vector:

```ts
handleWorldPosition = add(node.position, handleVector);
```

After transforming:

```ts
newHandleVector = subtract(
  transformedHandleWorldPosition,
  resultingAnchorWorldPosition
);
```

## Avoid double transforms

When an anchor and one or both attached handles are selected together:

1. Capture the anchor and handle endpoints in world space.
2. Transform all selected world-space control points from that same captured state.
3. Reconstruct relative handle vectors from the final anchor position.

Do not transform the anchor first and then transform its already-relative handles again.

## Constraint behavior during manual editing

### Free

- The selected handle moves independently.
- The opposite handle is unchanged unless a pair constraint applies.

### Smooth

- Moving or rotating one handle keeps the opposite handle collinear.
- Preserve the opposite handle's length unless it is selected and transformed directly.

### Symmetrical

- Moving one handle mirrors the opposite handle.
- Both remain equal in length and opposite in direction.

### Vector

- Direct manual editing converts the edited handle to Free.
- The opposite handle retains its own behavior.

### Auto

- Direct manual editing converts the edited handle to Free.
- Do not immediately recompute and overwrite the user's manual edit.

Any behavior conversion caused by a transformation must be part of the same undo transaction.

---

# Patterned selection

Support commands for repeated editing workflows:

- Select All Incoming Handles
- Select All Outgoing Handles
- Select Anchors on Even-Indexed Nodes
- Select Anchors on Odd-Indexed Nodes
- Select Incoming Handles on Even-Indexed Nodes
- Select Incoming Handles on Odd-Indexed Nodes
- Select Outgoing Handles on Even-Indexed Nodes
- Select Outgoing Handles on Odd-Indexed Nodes
- Select Every Nth Anchor
- Select Every Nth Incoming Handle
- Select Every Nth Outgoing Handle
- Select Next
- Select Previous
- Reverse Path Direction

For closed paths:

- indexing starts at the stored first node,
- indexing follows stored path direction,
- path direction and first-node identity must be inspectable,
- reversing the path must produce deterministic corresponding selection order.

---

# Handle angle and length operations

Provide commands for:

- Match Active Handle Angle
- Average Selected Handle Angle
- Set Numeric Handle Angle
- Rotate Selected Handles by Numeric Angle
- Align Horizontally
- Align Vertically
- Match Active Handle Length
- Average Selected Handle Length
- Set Numeric Handle Length
- Equalize Selected Handle Lengths

Rules:

- Matching angles preserves each handle's existing length unless a length operation is also requested.
- Matching lengths preserves each handle's existing angle.
- Rotating with Individual Origins changes every selected handle by the same angular amount around its own anchor while preserving length.
- Matching an active handle's angle gives every selected handle the same absolute direction.
- Define angle conventions clearly in document coordinates.

This must support workflows such as selecting every other outgoing handle and rotating all of them in unison around their own anchors.

---

# Proportional editing

Use `O` to toggle proportional editing.

Initial behavior:

- Support Move first.
- Design the architecture so Scale, Rotate, and Shrink/Fatten can use the same influence system later.
- During a modal transform, unselected anchors within the influence radius may be affected.
- Mouse wheel adjusts influence radius.
- Display the influence radius.
- Initial falloffs:
  - Smooth
  - Linear
  - Constant
- Default to connected-only mode.
- Measure connected distance by accumulated distance along the path, not only Euclidean screen distance.
- Keep distance and falloff functions pure and unit tested.
- Design for an optional Euclidean-distance mode later.

For the first milestone, proportional editing applies to anchors. Do not silently apply it to unselected handles as separate control points. Attached handle endpoints follow affected anchors because handle vectors are relative. Explicit proportional editing of independent handles may be added later.

---

# Reference image

Allow loading a PNG, JPEG, or WebP as a non-exported background reference.

Controls:

- load,
- remove,
- show/hide,
- lock/unlock,
- opacity,
- X position,
- Y position,
- scale,
- fit to viewport,
- reset transform.

When unlocked, permit direct repositioning and scaling.

When locked, the image must not intercept path selection or editing.

The reference image must never appear in copied or downloaded SVG output.

---

# Exact Bézier subdivision

Subdivide cubic Bézier segments with De Casteljau's algorithm.

Subdivision must:

- preserve the exact original curve,
- support one or more cuts,
- produce stable anchor and handle values,
- preserve endpoint behavior and constraints where meaningful,
- assign sensible modes to newly created nodes,
- be covered by unit tests.

Do not approximate subdivision by sampling.

---

# First milestone

Implement a working vertical slice containing:

1. Project scaffold and development scripts
2. Strict TypeScript configuration
3. Canvas with pan and zoom
4. SVG page boundary
5. Create a simple open or closed cubic Bézier path
6. Import a basic SVG path
7. Object Mode and Edit Mode
8. Object, segment, anchor, and handle hit testing
9. Independent anchor and handle selection
10. Mixed anchor-and-handle selection
11. Box selection of anchors and handles
12. Active-element tracking
13. Direct handle editing
14. Modal Move, Scale, and Rotate
15. Modal transforms on handle-only and mixed selections
16. Pivot modes:
    - selection median,
    - selection bounding-box center,
    - active element,
    - individual origins,
    - page center,
    - 2D cursor
17. Free, Vector, Smooth, Symmetrical, and Auto-smooth behavior
18. Proportional Move for anchors
19. Exact Bézier subdivision
20. Patterned selection:
    - incoming/outgoing,
    - odd/even,
    - every Nth
21. Basic handle angle and length operations
22. Reference-image loading and controls
23. Undo and redo
24. Clean SVG path import and export
25. Copy complete path XML
26. Copy path `d` data
27. Unit tests for geometry, selection, transformations, handle constraints, falloffs, subdivision, and serialization
28. Required documentation

At the end of the first milestone, the user must be able to:

- load and position a reference image,
- create or import an open or closed Bézier path,
- toggle Object and Edit modes,
- select anchors, segments, and handles independently,
- select mixed anchors and handles,
- transform selections with Blender-style modal Move, Scale, and Rotate,
- choose a transform pivot,
- rotate multiple handles around Individual Origins,
- select patterned groups of handles,
- match handle angles or lengths,
- use proportional Move on anchors,
- change handle behavior and pair constraints,
- subdivide a segment exactly,
- undo and redo,
- copy clean SVG path XML into Inkscape.

---

# Required first-milestone tests

Add tests covering at least:

## Selection

- selecting a handle without selecting its anchor,
- selecting incoming and outgoing handles independently,
- mixed anchor-and-handle selections,
- box selection of handles,
- active-element changes,
- patterned selection on open paths,
- patterned selection on closed paths,
- deterministic selection after path reversal.

## Transformations

- Move, Scale, and Rotate modal previews use captured starting geometry,
- cancelling restores exact geometry,
- confirming creates one undo entry,
- rotating multiple handles around Selection Median,
- rotating multiple handles around Individual Origins,
- preserving handle lengths during Individual Origins rotation,
- avoiding double transformation when an anchor and its handles are selected together,
- mixed selections reconstruct relative handle vectors correctly.

## Handle behavior

- Free handles remain independent,
- Vector handles generate exact straight segments,
- manual Vector editing converts only the edited handle to Free,
- manual Auto editing converts only the edited handle to Free,
- Smooth preserves collinearity and independent lengths,
- Symmetrical preserves collinearity and equal lengths,
- automatic handles recompute after neighboring anchors move,
- handle conversion is included in the transform undo entry.

## Handle utilities

- matching selected handles to the active handle angle,
- matching lengths without changing angles,
- matching angles without changing lengths,
- numeric angle rotation,
- alternating-handle selection and transformation.

## Geometry and serialization

- exact De Casteljau subdivision,
- multiple subdivision cuts,
- import normalization,
- export uses expected absolute `M`, `L`, `C`, and `Z` commands,
- background image is excluded from SVG output.

---

# Shrink/Fatten specification

Implement after the first milestone is stable.

Shortcut: `Alt+S`.

This is not ordinary scaling and is not intended to be a mathematically exact Bézier offset. It is an editable control-polygon offset designed to preserve node identity and predictable corner behavior.

For one selected closed path:

1. Treat each consecutive pair of anchors as a straight control-polygon edge.
2. Determine path orientation.
3. Compute a parallel offset line for each edge.
4. Place each new anchor at the intersection of its neighboring offset lines.
5. Preserve node IDs where practical.
6. Reconstruct handles after all anchor positions are established.
7. Dragging one direction shrinks the path.
8. Dragging the opposite direction fattens the path.
9. Preview from captured starting geometry.
10. Confirm or cancel through the standard modal system.

Initially require a complete closed-path selection. Partial-path Shrink/Fatten may be designed later.

## Corner handling

- Preserve sharp corners rather than automatically rounding them.
- Use a configurable miter limit.
- For the initial implementation, clamp excessive miter displacement rather than inserting extra bevel nodes.
- Permit self-intersecting results to remain editable.
- Do not silently split, delete, or repair self-intersections.

## Handle reconstruction

After anchor positions are finalized:

### Vector handles

- Do not collapse them.
- Recompute each Vector handle so it points toward its corresponding adjacent anchor.
- Use the canonical one-third chord length so the corresponding cubic segment remains exactly straight.

### Free handles with independent constraint

- Preserve their prior direction and scale their lengths according to the change in the corresponding adjacent chord where practical.

### Smooth constraint

- Recompute a shared tangent from neighboring offset anchors.
- Keep handles collinear.
- Preserve independent incoming and outgoing lengths, scaled according to changes in adjacent chord lengths.

### Symmetrical constraint

- Recompute a shared tangent from neighboring offset anchors.
- Keep handles equal and opposite.
- Derive a shared length from the original configuration and local chord-length change.

### Auto handles

- Recompute automatically from the new anchor neighborhood.

Document that this operation offsets the straight anchor-to-anchor control polygon and then reconstructs Bézier handles. It is intentionally not an exact offset of the rendered Bézier curve.

---

# Inset specification

Shortcut: `I`.

Inset works only when exactly one closed path is selected.

Default behavior:

1. Duplicate the selected closed path.
2. Leave the original unchanged.
3. Select the duplicate.
4. Immediately enter Shrink/Fatten on the duplicate.
5. Drag inward for an inset.
6. Drag outward for an outset.
7. Confirm or cancel using standard modal controls.
8. Undo the entire compound operation in one step.

The result remains two independent closed paths.

Do not automatically create:

- a hole,
- a compound path,
- a Boolean subtraction,
- a ring object.

Implement Inset by composing Duplicate and Shrink/Fatten rather than maintaining a separate offset engine.

---

# Extrude specification

Shortcut: `E`.

Extrude applies to one selected contiguous chain of one or more path segments.

Default behavior:

1. Identify the ordered selected segment chain.
2. Create two duplicates of the selected chain.
3. Leave one duplicate at the original position.
4. Move the other duplicate interactively.
5. Connect the two outer endpoints of the stationary and moved chains.
6. Produce one new closed path representing the extruded region.
7. Preserve the selected chain's internal Bézier geometry.
8. Enter modal Move immediately after creating provisional topology.
9. Cancel removes the entire provisional extrusion and restores the original document exactly.
10. Confirm creates one undo entry.

For one segment:

```text
A -------- B
|          |
A' ------- B'
```

For a chain `A-B-C`, connect only:

- `A` to `A'`,
- `C` to `C'`.

Do not bridge corresponding internal nodes.

Initial restrictions:

- the selection must be one contiguous segment chain,
- disconnected segment selections are rejected with a clear status message,
- full closed-loop extrusion is unsupported,
- avoid redundant overlapping segments in final SVG topology,
- define and test path direction and resulting closed-path winding.

---

# Later tools

After the first milestone, implement in this order:

1. Shrink/Fatten
2. Inset
3. Endpoint extrusion
4. Segment-chain extrusion
5. Node Slide
6. Shear
7. Rip/Split
8. Path Knife
9. Polybuild
10. Bevel
11. More robust self-intersection analysis and optional repair

## Node Slide

Shortcut: `G`, then `G`.

Initially implement parametric slide:

- move a selected anchor along the local existing path,
- update adjacent handles,
- preserve local continuity where practical,
- use the standard modal confirm/cancel system.

## Shear

Implement as a pivot-aware modal affine transform with:

- X or Y orientation,
- numerical input,
- normal confirmation and cancellation,
- mixed control-point selections.

## Rip/Split

Define path-specific behavior:

- disconnect selected anchors or segments,
- create separate open endpoints,
- preserve remaining path order,
- enter Move immediately,
- cancel restores exact original topology.

## Knife

Initial Knife behavior:

- user defines a cutting line or polyline,
- insert exact or numerically stable intersection nodes where it crosses path segments,
- preserve the rendered curve shape when inserting nodes.

Do not initially implement Boolean splitting of filled regions.

## Polybuild

Provide a direct drawing mode that supports:

- click to create Vector geometry,
- click-drag to create Free handles,
- continue from an open endpoint,
- join endpoints,
- close a path,
- reshape a hovered segment,
- delete hovered anchors or segments.

## Bevel

Initially support selected sharp corner anchors.

Start with:

- bevel width,
- one curved replacement segment,
- corner anchors only.

Add segment count and profile controls later.

---

# Undo architecture

Use command-based history, compact geometry snapshots, or a hybrid approach.

Requirements:

- modal previews do not create history entries,
- confirming a modal operation creates one entry,
- cancelling creates none,
- compound operations such as Inset and Extrude undo in one step,
- behavior conversions caused by handle edits are included in the same entry,
- imported document changes are predictable,
- reference-image changes are handled predictably,
- avoid serializing the complete application after every pointer movement.

---

# User interface

Keep the interface minimal.

Suggested layout:

- narrow top menu or toolbar,
- central canvas,
- compact status bar,
- collapsible right panel for:
  - pivot mode,
  - proportional editing,
  - reference image,
  - SVG output,
  - active element properties,
  - handle angle and length.

The canvas remains the primary interface.

Show contextual status instructions, for example:

```text
Rotate: move pointer | X/Y constrain | type angle | Enter confirms | Esc cancels
```

Avoid building a large design system.

---

# Code quality requirements

- Enable strict TypeScript.
- Avoid `any`.
- Keep geometry functions pure where practical.
- Add comments for non-obvious mathematics and topology rules.
- Add tests before or alongside geometry-heavy features.
- Keep files focused.
- Use descriptive names.
- Do not place the entire editor in one React component.
- Centralize command and shortcut dispatch.
- Centralize modal-operation state.
- Centralize coordinate conversion.
- Use screen-space hit tolerances that remain usable at different zoom levels.
- Recalculate modal previews from captured starting geometry to avoid floating-point drift.
- Separate document state from transient rendered Paper.js objects.
- Separate geometry operations from UI components.
- Do not rely on undocumented Paper.js internal behavior.

---

# Documentation

Create:

- `README.md`
- `AGENTS.md`
- `docs/ARCHITECTURE.md`
- `docs/INTERACTION_MODEL.md`
- `docs/GEOMETRY.md`
- `docs/ROADMAP.md`
- `docs/SHORTCUTS.md`

`AGENTS.md` must explain:

- project purpose,
- commands for running, testing, linting, and type checking,
- architecture boundaries,
- geometry conventions,
- handle behavior and constraint conventions,
- selection conventions,
- keyboard conventions,
- testing expectations,
- deliberately out-of-scope features.

---

# First response and execution

Before writing substantial code:

1. Summarize the proposed architecture.
2. Identify important ambiguities, risks, or implementation traps.
3. Propose the exact first-milestone file structure.
4. State any assumptions being made.
5. Then proceed without waiting for approval unless a decision would fundamentally alter the architecture.

Run the application and tests as work progresses.

Before declaring the milestone complete:

- fix build failures,
- fix TypeScript errors,
- fix test failures,
- run linting if configured,
- verify the primary interaction flow manually,
- update the documentation to match the actual implementation.

At completion, report:

- files created,
- architecture implemented,
- features working,
- tests added and results,
- known limitations,
- exact commands to run the application,
- recommended next development task.
