# Resolved offset crossings — 2026-10-30

The former pre-cleanup regularity guard rejected curved folds before the checkbox could handle them. The old cleanup used sampled intersection points and kept the longer closed branch. **Dissolve crossings** now uses samples only to propose parameter cells, solves intersections on actual normal-offset curves with safeguarded Newton iteration, trims the loop to that solved point and creates independent Free corner handles. Surviving source intervals retain their tangent-constrained fit and true-normal checks. Exact miter/bevel Lines remain explicit.

Closed branch choice uses the original contour orientation and forward/inverted validation; it does not depend on branch length or the source seam. A bracketed inverted open endpoint can trim to a solved cusp. No positive terminal bracket, ambiguous touches/overlaps, unresolved roots, multiple plausible material islands, total collapse and inter-contour collisions reject safely. This is per-contour dissolution, not a Boolean union tool.

## Focused geometry evidence

Scalar debug calls at .25 document units, excluding parsing; timing is scoped computation, not GUI latency. Reported error describes retained branches only. Deliberately discarded loops must not be included in ordinary full-source error comparisons.

| Case | Result | Retained sampled estimate | Approx. fit time |
| --- | --- | --- | --- |
| [Synthetic rounded quad](rounded-quad-before.svg), −80u | 17 pieces, one loop dissolved; raw mode remains guarded | .161502u | 27ms |
| Same quad, −100u | 18 pieces, one loop dissolved | .166248u | 26ms |
| [Analytic open parabola](analytic-open.svg), −60u | Two arms, one new intersection corner | .049298u | 1ms |
| Four-cubic ellipse (radii100/40), −30u | Four pieces, two pointed corners, two loops dissolved | .050396u | 6ms |
| Closed bowl, −60u | Five pieces; main loop and two corner intersections trimmed | .056069u | 3ms |

For `P(t)=(100t,100(t−.5)²)`, right offset −60u intersects at `t=.5±sqrt(1100)/100`, exactly `(50,61)`. The .25u probe resolves `(50,61.0000357115)`; the .01u regression requires corner error below .0001u and independently checks retained true-normal arms. The removed middle interval includes both cusps and the inverted section. The closed bowl has the corresponding exact `(100,61)` corner. The ellipse passes all four source seams, reversal and reflection; an everywhere-inverted circle still rejects, while ordinary +400u circle cleanup retains four curves. An acute Line seam keeps its explicit bevel edge. A collapsed-handle inner offset trims to cusp `(6.8567136049,−4.1213426495)` in both source directions without adding a backward connector.

Root residual is bounded by fitting tolerance/256; shared endpoint/adjacent-handle displacement is included in the fitting budget. Final curve crossings, orientation and compound nesting are checked. Existing8192-point/depth18/shared work/deadline caps remain. This is practical sampled/fitted geometry, not universal mathematical certification.

Format, **403 offline workspace tests**, strict Clippy and workspace build pass. New Session coverage checks Object/Edit invalid raw→valid dissolve, retained source/opaque XML, zero and setting revisits with stable IDs, failed Confirm/Save, exact cancel, one undo, saved checkpoints and reopen. Final debug binary: `53655f204a499f6aa3de3c1cda38d524f10420f8abad8231cbcc6e94ad497369`. Raw fixtures/probe output/check logs remain in `target/validation/offset-crossings-20261030/`.

## Native workflow and local package

An owned Sway/pixman session reproduced the rounded quad's −80u wall even with the old cleanup enabled. In the repaired Edit workflow, F6 transfers to the live controls; enabling **Dissolve crossings** recovers the requested −80u preview with one branch removed, 17 pieces and a .161502u retained estimate. Turning dissolution off rejects the fold while preserving the last finite preview; turning it on restores identical geometry and IDs. Cancel restores exact source with no history/dirty change. Apply creates one history entry; Save, exact Undo/Redo, saved checkpoint and cold reopen retain the copied IDs, Free modes and geometry.

Dark 18pt text at 600×800 verifies narrow Settings/Back and a −30u ellipse with two dissolved branches, four editable nodes and two pointed corners. The [narrow screenshot](native-ellipse-dark-narrow.png) includes the ordinary canvas tooltip. The normal Edit checks used binary `d78cc7e9…`; only embedded Help text changed before the final debug rebuild, with geometry/app source hashes matching the native freeze.

[![Resolved inset with corner nodes](native-dissolved-corners.png)](native-dissolved-corners.png)

[Raw guard](native-raw-guard.png) · [Ellipse source](ellipse-before.svg) · [Saved rounded-quad SVG](rounded-quad-saved.svg). These fixtures are synthetic, GPL-3.0-or-later, and do not modify user artwork.

The exact local [AppImage](../../../../dist/offset-crossings-20261030/Bezziator-0.1.0-x86_64.AppImage), SHA256 `cae15e62daed22fe40907fc4a3c45e17b0e513aef4c686c5ef1c7f62d08f64ab`, passed Object-mode invalid→dissolved −80u, one Apply, SVG Save and cold reopen with exact authored IDs/modes/geometry. [Build information](../../../../dist/offset-crossings-20261030/build-info.json) records 131 matching source hashes; artifact/checksum verification passes. [Package preview](package-dissolved-preview.png).

The test app, compositor, private bus and input processes are stopped; all 12 recorded PIDs are absent and the compositor socket was removed on normal exit. All 60 archived files and three root artwork hashes remain unchanged. This is scoped automated native evidence, not GNOME/Mutter, hardware or human acceptance. No installed application was replaced and no publication occurred.

The geometry follows the normal-offset tangent and singularity equations described by [Patrikalakis, Maekawa and Cho](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node219.html), their [cusp/crossing discussion](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node220.html) and [intersection equations](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node221.html). No external implementation code was copied.
