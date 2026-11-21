# Full raw offset traces — 2026-10-30

With **Dissolve crossings** off, offsets now retain the full generated trace: inverted intervals, cusp transitions, loops, original open endpoints, globally inverted geometry and generated contour collisions. Only dissolved output uses material orientation, edge-direction, nesting and collision rejection. Original closed-source fill-side ambiguity still matters when selecting the signed material side; touching/crossing source contours and redundant nonzero boundaries remain guarded. Undefined actual source tangents, finite/tolerance/resource failures and SVG preservation guards remain.

Regular source spans keep their existing whole-span path. For reversing spans, bounded velocity/acceleration interval checks isolate sign-changing offset cusps, and every source interval is fitted in order with its correct forward or negated endpoint tangent. Validation cells do not become editable nodes. Bounds use original analytic derivatives, avoiding cancellation from repeatedly splitting tiny position controls. Independent raw verification includes every original normal-offset branch; no loop or terminal interval is deliberately discarded. Miter/bevel construction at source corners retains the existing policy.

## Focused geometry evidence

CPU/debug scalar probes at .25 document units, excluding parse/GUI time. Dense errors independently compare2048 true-normal stations per source cubic with256 stations per output curve in both directions. Practical sampled bounds are not mathematical certificates. Raw traces report zero dissolved branches in every row.

| Raw case | Curves | Full-source dense error | Scalar time |
| --- | --- | --- | --- |
| [Synthetic rounded quad](../offset-crossings-20261030/rounded-quad-before.svg), −80u | 19 | .109059u | 20ms |
| Four-cubic ellipse100×40, −30u | 8 | .040975u | 9ms |
| [Open parabola](../offset-crossings-20261030/analytic-open.svg), −60u | 3 | .007057u | 1.5ms |
| Four-cubic R100 circle, −120u | 4 | .024930u | 4ms |
| Collapsed-start-handle inner fold, +8u | 3 | .060998u | 4ms |

The raw ellipse retains its original-offset cardinal tips at local x=±70; dissolved mode instead trims to corners near±60.622. The parabola retains both cusps and the inverted middle through `(50,60)`, together with its original endpoints; dissolved mode removes that interval at `(50,61)`. One-sided fitted tangents reverse at each raw cusp and remain Free/unsymmetrical. The globally inverted circle retains four original span boundaries with negated source tangents; dissolution still rejects its material collapse. The terminal-fold trace retains both its original endpoint and solved cusp, while dissolution trims the endpoint. Reversal, reflection and a narrow reversed interval missed by256 uniform stations have focused coverage.

Raw compound output can cross, reverse edges or reorder nesting. New Session coverage exercises such output in Object/Edit modes, exact zero/settings revisits and stable IDs, raw/dissolved toggles with atomic dissolved failure, retained source/opaque XML, exact cancel, one undo, Save/checkpoints and reopen. Existing dissolved-corner, seam/reflection, cleanup and four-curve ordinary-circle regressions still pass.

Format, **406 offline workspace tests**, strict Clippy and workspace build pass. Embedded Help was finalized before freezing binary `c52537a2d3bfd936dd56d54217641408b50299e0662dbaf1e43b8454468fecba`. Probe sources, output JSON and check logs remain under `target/validation/offset-raw-20261030/`. That binary's native Edit −80u raw/dissolved toggles, exact Escape cancel, one Apply, Save/Undo/Redo and cold reopen passed. The later [island repair and final package](../offset-islands-20261030/README.md#native-and-packaged-checks) retain this raw behavior and record the combined native/package closeout. Human acceptance, installation replacement and publication are not implied.
