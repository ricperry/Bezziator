# Live subdivision and simplify/refit

Use **Subdivide Selected Segments** or **Simplify Selected Subpaths** from F3, the menu or the Refinement inspector.

- **Subdivide:** choose 1–64 **new nodes per segment**, at equal parameter cuts. Object/Subpath selection expands owned edges; explicit segments and adjacent explicitly selected node pairs contribute edges once. Handles alone add none. Line/Q/C subdivision preserves shape; straight closing seams share the original endpoint. Arc subdivision remains guarded.
- **Simplify:** selected refs choose their owning subpaths; Objects choose all. Live tolerance is in document units. Endpoints, closed seam/corners and meaningful opaque landmarks remain; retained nodes keep their positions/IDs. Line/Cubic refitting uses a bidirectional sampled deviation estimate after handle constraints, **not a certificate**. Q/Arc fitting remains guarded. Tight tolerances or calculation limits can reject a preview safely.

Change the native count/tolerance fields during preview: every update starts from the captured source. **N/Back** and field focus preserve it. Field Enter/text editing stays native; canvas **Enter/LMB** or **Apply** commits once, **Esc/RMB/Cancel** restores exactly. Tolerance 0 restores the seed; no reduction creates no history. Search/files/genuine deactivation cancel. Cached subdivision IDs survive count revisits. Exact controls may retire incompatible generated/Symmetrical modes while opposite coordinates stay fixed.

Format, **305 tests**, strict Clippy and build pass. Private Sway native checks covered light1440×1000 subdivision Count1→64→1, exact cancel, Count2 (44 nodes/42 edges), fixed original anchors, focused children/hidden controls, Apply and Save/undo/redo. Dark18pt600×800 verified the saved input, live Simplify1u (44→16 nodes; sampled max0.06211u), Settings/field Enter, zero no-op, tolerance revisits/cancel, commit and actual Save/reopen with authored IDs/modes intact. Q/Arc/error cases have pure-test coverage, not this native workflow. All three apps exited normally; owned helpers and private sockets were verified absent. The full editing goal remains open.

[Before](before.svg) · [Saved subdivision / simplify input](subdivided.svg) · [Saved simplify](simplified.svg). Synthetic examples are GPL-3.0-or-later.

[![Subdivision preview](subdivide-preview-normal.png)](subdivide-preview-normal.png)

[![Narrow live simplify preview](simplify-preview-narrow.png)](simplify-preview-narrow.png)
