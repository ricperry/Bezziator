# Direct mixed selection

Enter Edit with **Tab**, then pick nodes, actual incoming/outgoing handles and segments directly. There is no target-type dropdown. Nearby control markers take priority inside the hit region, including controls lying on a curve. **Shift-click** adds/toggles different kinds together; active remains separate from selected.

Plain re-click retains the chosen target for dragging. **Alt-click** cycles overlapping controls, segments and their subpath; **Alt+Shift-click** cycles and adds/toggles. Drag a node/handle to Move; drag a segment to reshape only that segment with endpoints fixed. **G** instead moves the selected refs, deduplicating shared geometry. **Enter/release** confirms as appropriate; **Esc/RMB** cancels.

Box selection includes points and crossing segments where none of that segment's own endpoints/facing controls is boxed. It does not automatically select parent subpaths. **A** selects nodes/actual handles in Edit; **Invert Selection** uses the union of selected kind families (point fallback when empty). Explicit Object refs retain their family inside Edit. Named All Nodes/Handles/Segments/Subpaths, patterns, linked and shortest-route actions remain in Selection tools/F3.

Format, **371 tests**, strict Clippy and build pass. Private Sway light1440×1000 native checks on f2a verified 2px-offset node/handle-on-curve picking, select→actual drag with fixed far controls, mixed Shift/toggle/Alt cycling, segment box, family Invert, mixed G deduplication, exact cancel and undo/redo. Final e147 changes only import-output relocation admission; it does not change picking. Final e147 dark18pt600×800 also verified direct mixed node/outgoing-handle/segment selection with source/history unchanged. This is scoped runtime evidence, not platform or human acceptance.

[![Mixed node, handle and segment selection](mixed-direct-normal.png)](mixed-direct-normal.png)

[![Narrow mixed selection](mixed-direct-narrow.png)](mixed-direct-narrow.png)
