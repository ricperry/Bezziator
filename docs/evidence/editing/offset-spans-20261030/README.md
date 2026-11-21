# Whole-span inset/outset fitting — 2026-10-30

Offsets now attempt each complete regular source cubic before adding nodes. The fit preserves analytic endpoint tangent directions and solves two nonnegative handle lengths with bounded geometric reparameterization. Independent adaptive and interleaved true-normal points plus bidirectional geometric-distance checks decide acceptance. A failed fit prefers an interior inflection, then a guarded largest-error station or midpoint; an inflection alone adds no node. This is a general source-span fitter, with no circle-specific path.

The prior unconditional split at more than five stations caused unnecessary editable topology. Miter/bevel adjustments and explicit cleanup cuts still use the sampled fitter, which now also attempts the complete span first. Exact Lines, source boundaries/corners/seams, zero geometry/modes, captured preview identities, source preservation and the sole Session history remain.

## Paired geometry checks

Same CPU/debug core profile, .25 document-unit tolerance, median of three scalar calls (outer collapsed-endpoint row is one call). Timings exclude parsing and dense measurement; they are scoped comparisons, not end-to-end GUI latency. Independent measurement uses 2048 true-normal stations per original cubic and 256 output stations per fitted curve, with bidirectional exact point-to-line distances. The wave uses retained source provenance groups to keep that independent dense comparison bounded. These practical sampled errors are not mathematical certificates; fewer curves need not reduce every error or runtime.

| Case / signed amount | Curves before → after | Fit ms before → after | Dense error u before → after |
| --- | --- | --- | --- |
| Four-cubic R100 circle +1u | 64 → 4 | 12.28 → 7.25 | 0.123173 → 0.000618 |
| Four-cubic R100 circle -1u | 56 → 4 | 10.32 → 7.08 | 0.120715 → 0.000679 |
| Four-cubic R100 circle -70u | 32 → 4 | 7.35 → 4.33 | 0.012748 → 0.014565 |
| Four-cubic R100 circle +80u | 64 → 4 | 15.45 → 10.85 | 0.019178 → 0.016535 |
| Four-cubic R100 circle +400u | 128 → 4 | 38.42 → 17.46 | 0.013266 → 0.082703 |
| Inflected cubic +0.01u | 28 → 1 | 4.10 → 2.43 | 0.091050 → 0.006254 |
| Inflected cubic +8u | 30 → 4 | 3.97 → 6.58 | 0.107577 → 0.123485 |
| High-curvature arch +20u | 16 → 4 | 2.83 → 5.05 | 0.013443 → 0.102978 |
| High-curvature arch +30u | 16 → guarded | 2.54 → 0.03 | 0.121362 → — |
| Collapsed-control straight cubic +8u | 1 → 1 | 0.05 → 0.06 | 0.000072 → 0.000072 |
| Reflected two-contour compound +10u | 96 → 8 | 27.77 → 19.45 | 0.029631 → 0.002512 |
| 128-cubic wave +10u | 178 → 128 | 64.28 → 48.37 | 0.124460 → 0.124460 |
| Collapsed endpoint cubic -8u | 16 → 3 | 2.12 → 5.23 | 0.079642 → 0.072844 |

The arch +30u and the collapsed-endpoint inner +8u now reject a detected/unresolved offset cusp/fold rather than silently smoothing it. A small factored-velocity check preserves eligible one-sided outer offsets through the sampled fitter with an independent true-normal check. Exact monotone straight cubics retain the line route. This remains a conservative regularity policy; adjust/split the source or reduce distance when it cannot resolve the tangent. Existing optional sampled crossing-loop cleanup passes its tapered-stem and live Session regressions; it does not solve curved cusps or Boolean unions.

Raw reproducible probes, frozen fixtures, pre-change source, isolated baseline probe workspace, paired JSON and check logs remain under `target/validation/offset-fit-20261030/`. No shared source was swapped to obtain the baseline.

## Native and transaction evidence

Owned private Sway checks show R100 Object +20u at .25u changing 64→4 curves and +400u changing 128→4, including Edit-mode Apply with one undo. The native 600u-wide S fixture stays one curve at +.01u and uses seven at +20u; the reflected evenodd compound keeps two contours/eight curves at +20u. Actual Save, exact-source Undo/dirty and exact saved-source Redo/clean pass. Native JSON lives under `target/validation/offset-spans-20261030/`. The final `7178f4bd…` source binary also cold-reopens the saved reflected compound with exact source and authored IDs/modes, clean state and empty history. A native Pen-style collapsed-endpoint cubic (`M200 600 C200 600 600 100 800 400`) offsets outward +20u successfully into five fitted curves (.151u sampled estimate at .25u tolerance). The common whole-span checks used the preceding source freeze; the final binary adds the bounded one-sided-endpoint path without altering that fitter. Final dark/narrow and package closeout are recorded separately.

[Before: +400u, 128 curves](baseline-circle-400.png) · [After: four anchors](candidate-circle-400-four-nodes.png) · [Reflected compound](candidate-reflected-compound.png)

Format, **398 offline workspace tests**, strict Clippy and workspace build pass. New regressions cover four-curve circles through +400u/−70u with dense true-normal error/tangents, small/large inflection offsets, a narrow fold missed by 256 uniform stations, one-sided collapsed endpoints in both orientations, nearest-mesh equivalence, reflected compound stable previews, atomic failure, cancel/one undo and Save/reopen. Human acceptance and broader platform coverage remain separate. No commit, installation replacement or publication is implied.

## Local application closeout

The final source build also passed dark 18pt, 600×800 Edit-mode +400u, one-entry Apply and selection framing with four editable anchors. [Rendered output](four-node-circle-dark-narrow.png) and [preview state](four-node-circle-dark-narrow.json) retain that check. Native evidence used the isolated software-rendered Sway session; it does not establish GNOME/Mutter, physical input devices or human workflow acceptance.

The new [local AppImage](../../../../dist/offset-spans-20261030/Bezziator-0.1.0-x86_64.AppImage), SHA256 `91541df5dcf94ddd62550b55bdf365e346735e4306b38479d47f22f2093e2075`, passed a byte-identical packaged run: four-curve Edit-mode circle +400u; one-curve S +0.01u across its inflection; seven-curve S +20u when the tighter geometry required subdivision; exact cancellation and normal exit. [Packaged checks](package-checks.json) record the results. Package [checksums](../../../../dist/offset-spans-20261030/SHA256SUMS) pass and all 130 source hashes in the [build record](../../../../dist/offset-spans-20261030/build-info.json) match. Earlier neutral-input, pointer-capture, selection and file behavior remains covered by existing tests.

Final read-only geometry review found no remaining blocker, including the one-sided endpoint extension. Test sessions are stopped; all 60 archived originals and three root artwork files retain their original hashes. The user's installed application was not replaced.
