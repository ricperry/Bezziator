# Bezziator Agent Notes

## Purpose

Bezziator is a focused browser SVG path editor for cubic Bezier geometry. It is not a general illustration suite.

## Commands

- Run locally: `npm run dev`
- Test: `npm run test`
- Type check: `npm run typecheck`
- Build: `npm run build`

## Boundaries

- `src/core` owns document state, geometry, selection, transforms, history, import/export, and pure behavior.
- `src/editor` owns reducer state, commands, modal operations, and viewport conversions.
- `src/canvas` owns Paper.js rendering and pointer interaction only.
- React and Paper.js must not become the source of truth for geometry.

## Geometry Conventions

- Coordinates are page-space pixels.
- Cubic handles are stored relative to their anchor.
- Handle endpoint world position is `anchor.position + handleVector`.
- Export uses absolute `M`, `L`, `C`, and `Z` commands.

## Handle Conventions

- Handle behavior is per incoming/outgoing handle: `free`, `vector`, or `auto`.
- Pair constraint is per node: `independent`, `smooth`, or `symmetrical`.
- Smooth keeps handles collinear while preserving opposite length.
- Symmetrical mirrors handles with equal length.
- Manual editing of `vector` or `auto` handles converts only that edited handle to `free`.

## Selection Conventions

- Paths, segments, anchors, incoming handles, and outgoing handles are independent selectable refs.
- Selection state is transient and separate from persistent path geometry.
- The active element is tracked separately from the selected set.

## Keyboard Conventions

- Canvas-focused shortcuts follow Blender-like commands where practical.
- Prevent browser defaults only when the canvas has focus and the shortcut is relevant.
- Modal transforms preview from captured starting geometry and create one undo entry on confirm.

## Testing Expectations

- Add or update Vitest coverage for core geometry, selection, transform, serialization, and handle-rule changes.
- Prefer testing pure core modules over browser or Paper.js behavior.

## Out Of Scope

- Text tools, gradients, filters, masks, clipping paths, page layout, Tauri packaging, and general illustration workflows.
