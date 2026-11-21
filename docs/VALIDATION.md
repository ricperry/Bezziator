# Validation and evidence plan

Status: active evidence plan. [R0_FEASIBILITY.md](R0_FEASIBILITY.md) separates completed feasibility probes from pending application/runtime/interoperability checks. No technical check implies human acceptance.

## Checks by layer

| Layer | Meaningful checks |
| --- | --- |
| Geometry | Analytic examples and invariants for handles, affine transforms, exact subdivision, topology/ref remapping and approximation bounds. |
| Session | Commands from captured start; exact cancel including topology/selection/IDs; one confirm entry; no-op none; undo/redo source-tree/geometry agreement; saved checkpoint behavior. |
| SVG | Namespace-aware semantic round trips, unchanged opaque content, refs/IDs/styles/units/metadata, finite serialization, malformed input/resource limits. |
| GTK | Actual app run and rendered inspection; focus routing, native text controls and their own undo/redo precedence, menu/shortcut equivalence, pointer picking, modal lifecycle, themes/large text/narrow mode. |
| Interoperability | Pinned Inkscape open/save/reopen corpus, source semantics and independent appearance comparison; explicit limited-support reports. |
| Path/node coverage and adoption | Pinned Inkscape workflow inventory classified as retained, adapted, extended, or unsupported/unresolved; deterministic geometry/interaction fixtures and documented command/host-adapter guarantees. |
| IO | Read/write errors, disk full, permission failure, cancellation, external modification, atomic replacement and dirty state. |

The root workspace uses `cargo fmt --check`, `cargo test --offline --workspace`, `cargo clippy --offline --workspace --all-targets -- -D warnings`, and `cargo build --offline --workspace`. The historical R1 result is recorded in [R1_CORE.md](R1_CORE.md); current R2 tests/native evidence are in [R2 checks](evidence/r2/checks.md). Add focused tests to affected crates rather than mirroring implementation text. Passing these commands alone is not UI, compatibility, or stage acceptance.

## Minimum fixture families

- Open/closed multi-subpath objects, holes under both fill rules, reversed directions and marker/dash effects.
- All path command families including relative/smooth forms, arcs, quadratics, close seams, degenerate/zero-length segments and extreme coordinates.
- Nested affine transforms, nonuniform scale/reflection, singular transforms, viewBox/unit/preserveAspectRatio combinations.
- Namespaces, comments/unknown nodes, defs, gradients, CSS and inherited style, text, masks, clips, filters, `<use>`/clones and references.
- Real pinned Inkscape layers/namedview/metadata; node-type indexing after reverse/topology; LPE original-d/path-effect/d links, parent/group effects and otherwise plain paths referenced as linked LPE inputs; incomplete-dependency edit blocking; foreign extension metadata.
- G/R/S numeric/axis/pivot/snap/proportional combinations; direct handle moves and all mixed modes; duplication/extrusion canceled before and after movement.
- Offset/fit/boolean stress cases only when those tools enter scope, with declared tolerance and resource caps.

Each fixture records origin/license, expected editable/preserved/preview status, comparison tool/version, semantic assertions, and any rendered tolerance. Do not use root user artwork as a destructive test fixture. Copies for tests need explicit suitable scope and provenance.

## Evidence quality

Record exact revision, environment, commands and result. Distinguish source inspection, existing screenshot inspection, a new running-app screenshot, automated tests and human workflow acceptance. A correct-looking preview does not prove XML preservation; a semantic round trip does not prove visual fidelity. Both are required where claimed.

Use verified agent-owned GUI/browser sessions for automation; do not enumerate/control the user's personal browser. If runtime isolation or a tool is unavailable, report the limitation and keep that check pending. Never re-label a mocked/test-only path as native runtime evidence.

Performance measurements use the same input/settings and include end-to-end latency, memory and result fidelity. Do not infer GPU superiority from a kernel microbenchmark. Broaden testing after meaningful new changes or unresolved failures, not by endlessly repeating a clean suite.
