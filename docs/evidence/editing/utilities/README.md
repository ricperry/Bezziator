# Align, space, random and path-text copy

Use **Align X/Y**, **Space X/Y** or **Randomize X/Y** from F3/menu or the inspector.

Items use Object > Subpath > connected selected Segment run > uncovered Anchor > actual Handle ownership. Shared/covered targets move once. Object/Subpath/run representatives use document curve-bounds centers; a single Segment uses its endpoint midpoint; nodes/handles use their points. Source order breaks spacing ties.

**Align reference** uses Active item or Selection bounds. A covered active maps to its owning item and stays fixed; an eligible separately active unselected reference works too. Space/Random use captured representative min/max. Live **Strength0–1** blends from the capture; random X/Y samples are generated once, so settings revisits never reroll. Zero/no-op creates no modes/history. Rigid runs retain facing controls through native manual modes; incompatible pair requests reject atomically.

**N/Back** and native field Enter/Tab retain preview. **Apply/canvas Enter** commits once; **Esc/RMB/Cancel** restores exactly. Native text undo/clipboard stays native.

**Copy Selected Path Element** / **Copy Selected d (local)** copy the complete owning path, including compounds/holes. One selected owner wins; multiple owners require an active owner among them. Element snippets depend on source namespaces/style/transforms/resources; local d excludes transforms. Neither is a standalone export.

Format, **326 tests**, strict Clippy and build pass. Final c860 private Sway light1440×1000 checked live Active/Bounds, three-object spacing, strength revisits/cancel and Save/undo/redo/checkpoints. Dark18pt600×800 checked six-control RandomY, captured revisits, fields/Settings, zero no-op, one-entry Save/undo/redo and clean cold reopen with exact authored IDs/modes/geometry. Anchors stayed fixed; control X stayed within roundtrip tolerance. Selected-third path/d clipboard checks used earlier abe; final c860 repeated native text copy/paste after the radio-choice fix. All four apps exited normally; known PIDs were absent. Three stale private sockets remain after automatic review rejected optional removal. Full goal remains open.

[Before](before.svg) · [Saved spacing](spaced.svg) · [Saved random](randomized.svg). Synthetic examples are GPL-3.0-or-later.

[![Spacing preview](spacing-preview-normal.png)](spacing-preview-normal.png)

[![Narrow random preview](random-preview-narrow.png)](random-preview-narrow.png)
