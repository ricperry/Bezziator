# Roadmap

This roadmap reflects the current implementation state rather than the original specification milestone list.

## Implemented

- Local React/Vite editor with Paper.js canvas rendering.
- Cubic Bezier document model with paths, nodes, relative handles, handle behavior, and node pair constraints.
- Object Mode and Edit Mode.
- Independent selection for paths, segments, nodes, incoming handles, and outgoing handles.
- Zero-length handle/node click cycling.
- Selected segment highlighting, selection bounding boxes, pivot lines, pivot markers, node marker shapes, and round handle markers.
- Modal Move, Scale, and Rotate with axis constraints and signed Scale behavior.
- Segment sub-mode with discrete endpoint, segment-start-handle, and segment-end-handle construction phases.
- Pivots: Median, Bounds, Active, Individual, Page Center, and 2D Cursor.
- 2D cursor placement menu with page origin, page center, active object, and free placement.
- Proportional Move for selected anchors.
- Node type menu for Free, Vector, Smooth, Symmetrical, and Auto-smooth.
- Automatic conversion warnings when transformed handles break Smooth or Symmetrical node constraints.
- Endpoint extension, connected-chain extrusion, and disconnected-node line extrusion with live cursor placement.
- Closed-path and selected-segment inset/outset by duplicating geometry and offsetting sampled curve normals, with optional sampled self-crossing dissolve.
- Delete selection, handle collapse, close path, fill/join endpoints, merge nodes, and break path.
- Endpoint joining that preserves nonzero connecting handles.
- Alignment and distribution tools for selected refs.
- Handle utilities: match angle, match length, and rotate selected handles.
- Exact midpoint subdivision for selected segments.
- SVG path import/export with cubic normalization.
- Reference image loading, opacity, display, removal, and background adjustment Move/Scale/Rotate.
- Undo/redo.
- Hints overlay and status bar.
- Resizable settings panel with minimum width behavior.
- Core test coverage for selection, transforms, handles, topology, alignment, geometry, and reducer behavior.

## Near-Term Work

1. Copy/paste in all modes.
2. Add path while in edit mode should add the path to the editor not to object mode curves.
3. Add numeric modal input for transforms.
4. Add Ctrl- behaviors during angular transforms throughout all modes to constrain to discrete angular values (angles of 15deg). Final resulting angle should be a multiple of 15deg.
5. Add clearer transform readouts in the status bar or hints overlay.
6. Add richer patterned selection UI for odd/even and every-Nth options.
7. Add browser-level interaction tests for canvas workflows.
8. Improve side-panel affordances for active-path selection and multi-path utilities.
9. Add more explicit tool modes for topology operations where useful.
10. Revisit `GG` node slide trailing-segment fitting. The current composite cubic fit is usable, but future work should improve the general solution for preserving trailing segment shape smoothly across the original node position, without direction locking or visible handle magnitude jumps.

## Later Work

1. Direct Shrink/Fatten without path duplication.
2. Segment-chain extrusion refinements.
3. Node Slide refinements.
4. Shear/perspective.
5. Cage warp.
6. Rip/Split.
7. Knife.
8. Polybuild.
9. Bevel.
10. More complete reference image management.
11. Optional packaging or deployment targets.

## Current Constraints

- Bezziator remains scoped to SVG cubic path editing, not a full illustration suite.
- Text, gradients, filters, masks, clipping paths, and page layout remain out of scope for now.
- The app currently prioritizes pure core behavior and deterministic model updates over deep browser automation coverage.
