# Inset responsiveness and neutral invocation repair — 2026-10-30

The reported regression concerns nontrivial paths decomposed into many short segments. The offset geometry/sign policy remains document-space material expansion/inset with the existing compound-hole, transform, join, cleanup and SVG preservation guards.

## Causes and changes

- Fresh **I** reused the last offset distance. Fresh invocation now starts at **0u**, including after numeric input, cancellation or an earlier Apply. Returning from a native field or N/Back resumes its configured amount.
- Wide-inspector/menu pointer travel did not update the canvas's cached pointer. Fresh modal tools now sample their own window's GDK surface and map its pointer into canvas coordinates. If the surface position is unavailable or the canvas allocation is hidden, the origin is explicitly deferred. The native CSD margin is subtracted from surface pointer coordinates and added to the inverse capture-region mapping; this also fixes a 40px region shift with 20px window margins. Fresh **S** retains factor 1; fresh **E** retains zero displacement. Stationary Move/Extrude ignores snapping until displacement, so an off-grid active point cannot snap on Enter with no motion.
- Offset reused Slide sampling, which subdivided every exact line into eight artificial intervals. This enlarged crossing work and caused paths above 255 generated segments to hit Slide's 2048-sample limit. Offset verification now uses exact Line stations and adaptive Cubic control-flatness subdivision retaining the historical minimum of three levels, with an 8192-station buffer limit, depth 18 and the existing common 1,000,000-work/two-second cooperative failure policy. Source/parallel-curve sampling keeps its existing 8192 cumulative limit.
- The offset fitter uses its already sampled polyline stations with the existing endpoint-tangent/nonnegative-handle/32-iteration solver. The independent bidirectional acceptance check retains eight stations per source line and minimum-three-level candidate sampling. It uses exact point-to-line distances against a tighter flattened candidate and adds its flattening error to the reported estimate, avoiding repeated cubic nearest-point refinement. Exact two-point spans remain Lines. This is still a sampled estimate, not a certified offset bound.
- Conservative expanded edge bounds reject disjoint pairs before the existing crossing/touch predicate. Narrow checks and source-order cleanup choices remain unchanged. Identical captured offset requests reuse their previous result, including a blocking error; a changed request recomputes from the captured source. Contiguous relative pointer samples in one dispatch batch accumulate fully but produce only their final offset fit. Other tools retain their existing motion processing.

## Focused verification

Format, **392 offline workspace tests**, strict Clippy and build pass. New coverage includes fresh zero after pointer/numeric/cancel/confirm; stale wide-inspector pointer replacement, deferred origin and inverse CSD pointer/capture mappings; stationary off-grid Object extrusion/Move with snap; repeat-result reuse/error recovery; 512-short-edge and 128-cubic-wave Object/Edit offset success, stable revisits, exact originals, cancel, one-undo and Save/reopen; and broad-phase crossing/touch preservation at multiple scales/translations. Existing curved deviation, compound holes/reflections, opaque payload guards, cancel/one-undo and Save/reopen tests also pass.

A disposable Rust harness measured the [same 128-cubic radial-wave SVG](../../../../fixtures/editing/inset-wave-128.svg) in both Object and Edit mode, tolerance 0.25u, distances +10u/-5u/0/revisit. The baseline was a copied pre-repair core/Session; the candidate used the repaired sources. Both were built offline with the same compiler/profile on this machine.

| Pure Session request | Baseline | Repaired |
| --- | --- | --- |
| Wave128, +10u/-5u, debug | ~197–204ms, work-limit failure | ~77–84ms, valid preview |
| Wave128, +10u/-5u, release | ~42–45ms, work-limit failure | ~12–15ms, valid preview |
| Repeated identical request, debug | ~200ms, repeats failure | ~0.1–0.6µs, reuses result |
| Wave128 exact zero revisit, release | ~1.6ms | ~1.4ms |

These are bounded synthetic measurements, not a universal path-size or frame-rate guarantee. The native dispatch/input checks and their environment limits are recorded below. Ignored raw harness/log artifacts are in `/tmp/bezziator-offset-bench/` and `target/validation/inset-latency-20261030/` for this session; these paths are not a published benchmark package.

## Native checks

Owned private Sway/Wayland checks reproduced the event backlog on the same 128-cubic fixture. After 16 changing relative-motion events totaling 136px, Escape restored the exact original source hash, history 0 and a clean document in both builds. The [baseline](baseline-changing.json) took **3600ms** from the last injected input to observed cancellation; the [final build](final-changing.json) took **171ms**. This is a changing-distance test, so it exercises the dispatch/fit improvements as well as request caching. Evidence output was enabled for both; timings include this bounded test environment's event processing and observation overhead.

The [native state excerpts](native-checks.json) also record valid Object I+10u on the wave, sampled 0.165u at 0.25u tolerance, Apply/Save with one history entry, exact XML output, Undo to the exact base/dirty state and Redo to the exact saved/clean state. The [rendered outset](wave-offset.png) was inspected. Fresh S at physical (600,450) captures canvas (600,337), factor 1/raw 0; Enter leaves history 0/clean. Starting four pixels inside the right canvas edge captures at (1148,337), `Locked` with zero relative events and no motion. These checks exposed and then verified the correction of the CSD mapping's earlier 40px bias. E with Ctrl/snap retains Move 0,0 and cancels exactly. Incomplete input 4e corrected to 4 confirms once, and the next fresh I starts at 0u.

The final Help-embedded build also passed the 600×800 dark 18pt Edit-mode check on the same wave: I−5u remains valid (sampled 0.151u at 0.25u), N/F6 retains that preview, and Escape restores the exact source. A subsequent stationary S/Enter leaves source/history/dirty state unchanged. The [dark narrow Edit output](edit-dark-narrow.png) was inspected; the compact footer elides its long readout at that width. Native evidence is incremental across the two behavior-equivalent source builds below.

Runtime editing checks used debug source build `852ffe8736869fbd97efc3c56cebde926abfbbeb58bd58b7bf7bf441ff81485d`; the final changing-distance run used `a265da3a008b960637c21aff8625fc4ba9543bc8d8b2aebf6abaca55114b92c8`, which only adds updated embedded Help/Shortcut text. The frozen source checks and raw native records are under `target/validation/inset-latency-20261030/`.

The new local [AppImage](../../../../dist/inset-latency-20261030/Bezziator-0.1.0-x86_64.AppImage) has SHA256 `766cc3ff75e1479291970b5ac36b9f10accf1de5ad1e606933b76add5820aa88`. Its [checksums](../../../../dist/inset-latency-20261030/SHA256SUMS) pass, and all 130 source hashes in the [build record](../../../../dist/inset-latency-20261030/build-info.json) match. A byte-identical test copy passed native fresh I0, Object I+10, Edit I−5 on the complex fixture, stationary S1 at the right canvas edge with granted capture, and stationary E0 with Ctrl; cancellation retained a clean document and the test app exited normally. [Packaged state checks](package-checks.json) record the scoped results. The installed AppImage and earlier build records were left untouched.

Final read-only review found no remaining material blocker after the cache validation, cubic sampling-density and CSD mapping corrections. The private compositor and input helper are stopped. All 60 archived originals and three root artwork files retain their original hashes.

The native evidence is scoped to an isolated, software-rendered Sway session. It does not establish GNOME/Mutter, physical AMD/input-device, broad accessibility or human acceptance. Existing whole-document source scans, bounded fitting/resource limits and unsupported SVG/curve restrictions still apply. No installation replacement, commit or publication is part of this repair.
