# Architecture

Bezziator keeps persistent geometry in an application-owned TypeScript model. Paper.js is used for drawing and canvas interaction only; it is not the source of truth for paths, handles, selection, history, or SVG export.

## Runtime Layers

- `src/core`: pure document behavior, geometry, selection, transforms, topology, alignment, SVG import/export, and most tests.
- `src/editor`: reducer state, undo/redo integration, modal operation lifecycle, and viewport conversion.
- `src/canvas`: Paper.js scene reconstruction plus pointer and keyboard event adaptation.
- `src/components`: React UI for toolbar, side panel, status bar, popups, and hints overlay.

## State Model

- Persistent document state contains paths, path nodes, styles, page size, and reference image metadata including opacity, position, scale, and rotation.
- Transient editor state contains mode, Segment sub-mode state, background adjustment mode, selection, active element, viewport, 2D cursor, pivot mode, proportional editing settings, modal transform state, and status text.
- Selection is stored as stable refs for paths, segments, anchors, incoming handles, and outgoing handles.
- Edit scope is tracked independently from visibility. Object-to-Edit transitions activate only selected paths; if none are selected, the Edit scope is empty until a path is created or explicitly brought into scope.
- History stores document snapshots with labels. Modal transforms preview from captured starting geometry and create one undo entry only when confirmed. Segment sub-mode confirmations push normal history entries, while active Segment state stores only the current construction phase needed to route undo/redo back to the matching phase.

## Core Modules

- `src/core/types.ts`: document, selection, transform, pivot, and editor-related shared types.
- `src/core/document.ts`: document creation, cloning, sample paths, node lookup, and canonical vector handle helpers.
- `src/core/vec.ts`: pure vector math and interpolation helpers.
- `src/core/selection.ts`: selection construction, active/control-point lookup, selection median, and bounds center.
- `src/core/hitTest.ts`: control and path/segment hit testing, including zero-length handle/node cycling.
- `src/core/handles.ts`: handle movement, node type conversion, pair constraints, vector/auto recomputation, and handle utilities.
- `src/core/inset.ts`: closed-path and selected-segment duplication, sampled curve-normal offsetting, optional sampled crossing dissolve, and inset/outset modal preview support.
- `src/core/transforms.ts`: Move/Scale/Rotate previews, pivot resolution, axis constraints, proportional Move, and handle constraint warnings.
- `src/core/topology.ts`: endpoint extrusion, deletion, handle collapse, close/fill/join, merge, and break operations.
- `src/core/alignment.ts`: align, space, and random distribution operations for selected refs.
- `src/core/subdivision.ts`: exact De Casteljau subdivision.
- `src/core/svg.ts`: SVG path parsing, cubic normalization, path data export, path element export, and document export.
- `src/core/proportional.ts`: connected-distance proportional falloff.
- `src/core/patterns.ts`: patterned selection and path reversal helpers.
- `src/core/history.ts`: undo/redo snapshot stacks.

## Rendering And Interaction

`src/canvas/PaperCanvas.tsx` rebuilds the Paper.js scene from editor state on each render. It draws page bounds, paths, handles, node markers, selected segment highlights, selection bounds, pivot lines, pivot markers, the 2D cursor, proportional radius, and box selection.

Canvas events are translated into reducer actions. Direct dragging starts a modal Move; keyboard transforms use the same modal engine. Segment sub-mode is activated by the global `P` shortcut, enters Edit Mode when needed, and creates normal `EditablePath` geometry through reducer-owned phases, selection refs, history, and the standard Edit-mode rendering path. From Object Mode, selected paths become the Edit scope; with no selected paths, Segment starts with an empty Edit scope so existing objects remain visible but non-editable. Its node-position phase draws only a dashed next-segment preview. Background adjustment mode targets the reference image through that same modal lifecycle while blocking normal path selection.

## UI Components

- `Toolbar`: mode toggle, Segment sub-mode activation, transform buttons, undo, redo, and selection count.
- `SidePanel`: pivot/proportional controls, alignment tools, path actions, handle utilities, reference image controls including background adjustment mode, and SVG import/export.
- `HintsOverlay`: live mode/tool/operation values plus pivot, cursor, selection, bounds, active item, zoom, and status.
- `StatusBar`: current status, mode, and zoom.
- App-level popups: node type menu and 2D cursor placement menu.

## Current Limitations

- Numeric modal input is not implemented.
- Proportional editing is implemented for Move on selected anchors.
- Most tests target pure core modules and reducer behavior; browser-level interaction tests are not yet present.
