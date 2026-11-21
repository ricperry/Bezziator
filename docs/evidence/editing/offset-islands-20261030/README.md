# Keep every dissolved island — 2026-10-30

The user's three17:41 screenshots show the same closed two-lobe source losing a valid lobe as the inset increases. The old algorithm classified a whole branch by net area before resolving all of its children, then supported only one resulting contour. The correction decomposes both children first and retains every valid region. A negative aggregate can contain a valid positive child; that is now a regression rather than a reason to discard it.

For interleaved contacts between otherwise simple leaves, bounded per-original-contour half-edge routing uses actual offset tangents, stable one-sided curve germs at authored tangent cusps, and normalized face winding. All selected boundaries are extracted, including holes. Original-direction/forward validation remains independent: uniformly inverted circles still collapse instead of becoming false material. This is not a union between different original contours/objects. Coincident/tangent ambiguities, inconsistent topology, source-preservation and resource limits still fail atomically.

## Concrete checks

The [durable curved dumbbell fixture](../../../../fixtures/editing/inset-islands-rounded.svg) is synthetic, analogous to the screenshots, and is not the user's unsaved artwork. At .25u tolerance it retains two closed islands at all three screenshot distances:

| Inset | Islands / fitted pieces | Retained sampled estimate |
| --- | --- | --- |
| −55.303u | 2 /22 | .069547u |
| −62.136u | 2 /22 | .069559u |
| −148.761u | 2 /14 | .055433u |

For −148.761u, an independent dense true-normal polygonization check finds two regions/no holes, total area≈25275.9898u². The fitted result measures≈25276.0202u² (256 stations/curve). Its analytic bounds are left `[142.532239,136.697388..273.277925,247.584793]`, right `[737.695151,142.205737..863.612496,257.282832]`, matching the independent region bounds within .002u. This is practical sampled/fitted evidence, not a mathematical certificate or execution of the user's original document.

The [strict Line fixture](dumbbell-before.svg) passes all12 source seams, both directions and reflection. A narrower right lobe proves a net-negative composite still contains a valid right island; at a later inset only its genuinely remaining left island survives. A hole inside the left lobe stays owned by the union of outer islands. The [closed-mouth outset](new-hole-before.svg) retains a newly created hole; signed group membership also keeps a separate original island inside that void. Source piece/run plus island slot keys prevent collisions between disconnected selected runs sharing one original SubpathId. Zero/raw/dissolved/amount revisits recover exact identities.

## Computation and transactions

Cached leaf meshes are reused for sibling-root broadphase, areas/winding and routing; only retained boundaries are fitted. Ignored straight-through contacts on one original curve are coalesced before fitting; authored nodes and true corners remain.

Same CPU/debug profile, median of five scalar calls at .25u, excluding parse/GUI time. Baseline is the corrected two-island implementation before trace reuse; final includes the routing and safety corrections:

| Curved inset | Time before→final | Counted work | Constructed sample points |
| --- | --- | --- | --- |
| −60u | 31.63→30.77ms | 49306→47787 | 5878→5161 |
| −100u | 38.51→37.97ms | 47863→45840 | 7055→6170 |

The reduction is modest; the large −148.761u case was previously rejected and now completes in≈52ms, so a fast failure is not presented as an equivalent performance baseline. Raw geometry remains unchanged.

Format, **416 offline workspace tests**, strict Clippy and build pass. Focused Session checks cover Object/Edit multi-island and large-curved routing, source/opaque XML, distinct/stable IDs, zero and mode/amount revisits, exact cancel, one undo, Save/checkpoints and reopen. Embedded Help was finalized before binary freeze `d07cfa172cdbc936165a74690ed6d2e981e139299f1ba4c9213363c0d63c5964`. Raw probes, paired metrics, independent-check evidence and logs remain under `target/validation/offset-islands-20261030/`.

## Native and packaged checks

An owned Sway/pixman session verified the final binary at 1440×1000: the curved −148.761u raw trace stays valid with 47 nodes/zero dissolved branches; enabling dissolution produces one copied object containing **both closed islands**, 14 nodes, and a .055433u sampled estimate. Raw→dissolved→raw and dissolved revisits restore identical SVG, geometry and IDs. Escape restores exact captured source with no history/dirty change. Apply creates one history entry; Save, exact Undo/Redo, saved checkpoint and cold reopen preserve both islands' authoritative IDs, Free modes and geometry.

[![Both islands retained at the large inset](native-dissolved-large.png)](native-dissolved-large.png)

[Raw large-offset trace](native-raw-large.png) · [Saved compound SVG](rounded-dumbbell-saved.svg). These are synthetic fixtures; the user's screenshots were inspected read-only and their unsaved original curve was not available.

The exact local [AppImage](../../../../dist/offset-islands-20261030/Bezziator-0.1.0-x86_64.AppImage), SHA256 `8a10502c334ad271f95b9758a592e546363c18b32f050004519e168550406229`, passes the same raw→two-island large-offset workflow at dark18pt/600×800. Settings/Back retains the amount; the two resulting subpaths enter Edit scope together and their controls are editable. One Apply, SVG Save and cold reopen preserve exact authored output state. [Build information](../../../../dist/offset-islands-20261030/build-info.json) records **132 matching source hashes**; artifact/checksums match.

[![Packaged dark narrow Edit mode](package-dark-editable.png)](package-dark-editable.png)

All 13 recorded private test PIDs are absent; the compositor socket was removed on shutdown. All 60 archived files and three root artwork hashes are unchanged. Native evidence is scoped to the owned Sway/pixman environment, not GNOME/Mutter, hardware or human acceptance. No installation replacement or publication occurred.
