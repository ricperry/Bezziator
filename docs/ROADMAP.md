# Native editing delivery roadmap

Current authority is the user's 2026-10-23 correction in [GOAL.md](../GOAL.md). Deliver the full demonstrated node/handle/path editing capability set, retain useful native improvements, and exclude booleans and later wishlist tools. Simplify delivery and verification rather than shrinking the editor into a basic MVP. No runtime capability is completed by this documentation change.

## Keep the existing foundation

The four-crate native application already provides CPU preview, Object/Edit scopes, independent refs, Pen drawing, per-side modes, numeric/direct G/R/S, pivots, snapping/proportional editing, one history and safe local SVG file flows. Existing source, guards and useful improvements stay. [ProgressTracker.md](../ProgressTracker.md) records actual implementation and limits.

R0–R3D records and the older R4–R6 stage names are historical. Their broad host-parity, adoption and evidence campaigns are not a dependency chain blocking missing editing tools. Reuse their relevant tests and evidence; do not restart the architecture or expand compatibility infrastructure by default.

## Deliver coherent editing groups

| Priority group | Work and practical verification |
| --- | --- |
| Next: direct node/handle control | Start with active-handle match-angle/match-length and 15° rotate utilities on existing transactions. Then handle angle/length constraints, fixed-endpoint segment reshape and curve slide/local-normal editing. Verify endpoints/IDs, mixed/generated modes, transformed geometry, direct feedback, cancel/one undo and affected Save behavior in the actual app. |
| Selection, drawing and topology | Complete same-kind/route/linked/pattern selection and hide/reveal/focus; primitives and drawing phases/continuation; duplication, endpoint/strip/disconnected extrusion, delete/connect/join/merge/break/split/separate/dissolve/reverse. Apply to intended selected targets and preserve compound structure and Edit scope. |
| Construction and shape refinement | Exact live-count subdivision, simplify/refit tolerance, duplicated inset/outset for closed paths and selected runs, and explicit crossing cleanup with honest limitations. Do not defer these substantive demonstrated capabilities as optional advanced wishlist work. |
| Utilities and finishing workflows | Alignment/spacing/random X/Y, tracing-image manipulation, selected path/d text copy, supported path import and usable SVG output. Native SVG Save is the primary file equivalent; full geometry clipboard, Bake/export-loss-report systems and legacy migration are not blockers. |

Groups may interleave as shared code or user-facing bugs justify. Every required GOAL capability remains tracked until implemented and usefully checked. Do not drop expected behavior solely because an archived helper had limited UI wiring. Archived implementation/tests inform reuse and bug discovery; they do not prove native correctness.

## Proportionate verification

For each changed group, state target/selection semantics and cancel/undo consequences, implement on core/SVG/Session rather than GTK truth, and add meaningful focused tests. Cover normal, finite, degenerate and error cases relevant to the operation. State practical tolerance/endpoint/failure limits for approximations without requiring a universal certification program.

Run the normal fmt/test/Clippy/build checks as appropriate to source changes, then exercise the affected native workflow and inspect representative UI output. Include cancel/undo and Save where affected. Reuse unchanged checks; documentation and wording changes need links/diff checks, not another build/evidence campaign. Keep concise status, known issues and representative screenshots instead of repeated versioned manifests and exhaustive acceptance packaging.

Ordinary SVG preservation, safe files and conservative unsupported-content guards remain requirements. A targeted host check may be needed for a changed metadata or SVG behavior; full Inkscape parity, generic adoption/ABI frameworks and comprehensive Bake/export-loss reporting are not completion gates. No universal SVG, platform, performance or human-acceptance claim follows without relevant evidence.

## Outside the current goal

Booleans are explicitly excluded. Knife, bevel, shear, perspective/cage and Polybuild were later wishlist items, not demonstrated requirements. General SVG authoring, an asset-manager/recovery/packaging ecosystem and universal host compatibility remain outside the focused editor. Keep existing code and historical evidence; this scope correction authorizes no implementation deletion, archive mutation, commit, push or publication.
