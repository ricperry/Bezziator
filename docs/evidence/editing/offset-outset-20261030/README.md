# Concave outset dissolution — 2026-10-30

The user-reported `assets/test2.svg` +47.725u at tolerance 0.25 previously stopped with an unresolved inverted/cusp branch while **Dissolve crossings** was enabled. Raw mode already worked. The captured five-cubic geometry is preserved in `fixtures/editing/outset-concave.svg`; neither user asset is edited.

The closed fast route now sends a matching-material mixed-direction leaf through the existing per-contour face-winding arrangement, even with no inter-leaf contacts. The reported shape has a contained positive overlap (winding 1/2): union-boundary extraction removes the internal reversed arm. Dissolution traces additionally use derivative phase changes as internal candidate landmarks. These do not become editable nodes. Newton refinement can terminate at the spatial floating-point floor while still meeting tolerance/256 residual; forward/material checks remain intact. Raw construction and fitting are unchanged.

The independent true-normal reference is one region/no holes, area 295805.982781 u² at 8192 stations per cubic, bounds(24.953730484,46.707343810)–(744.206110089,613.546144522). The crossing is source edge 0 at t=.057830059143908354 and edge 4 at t=.9953262139758422, Q=(410.1186642460965,294.1378765623476). The accepted fit has 14 curves, estimated retained-branch deviation 0.160952105 u at 0.25 u. Removed intervals are intentionally excluded from retained-branch error.

Core regressions cover positive 20/30/31.24/31.25/32/40/47.725/60/80u, primary and ordinary larger values under source reversal/reflection, the solved corner and full raw authored arm. Session regressions use Object/Edit capture, raw/dissolved/amount revisits with exact IDs, original-source preservation, cancel, one undo and Save/reparse/checkpoints. Earlier inverted-circle, islands, holes, source guards and raw regressions remain required.

An exact stationary contact or an extremely small nascent loop can remain numerically ambiguous; reversed 31.25 u has a candidate separation around 3e−11 u and rejects atomically. No partial geometry is published. Source ambiguity, genuine overlap/touch, total collapse in dissolved mode and finite/resource limits remain guarded. This is bounded per-contour cleanup, without cross-contour Boolean union or universal topology certification.

Format, all 419 offline workspace tests, strict Clippy and workspace build pass. Logs: `target/validation/offset-outset-20261030/checks/{fmt,tests,clippy,build}.txt`. Final embedded Help/app SHA256: `b3731990367b77c60b04fb41ad53ad7bec7e882aa9dbb03b2ba40658af71cbe9`. The original `assets/test2.svg` SHA256 remains `aa790c0bcf98477bbbba8b0ff599e43a5f08deb8337de21333eb8c8c3b926647`; `assets/TestFile.svg` remains `a2dc99f8ff1aa30c02924f5a31c3c2156c4626e964ae2122bd3612fe29574e44`.

## Native and package validation

An owned Sway/pixman session reproduced the exact error with a full copy of `test2.svg` at +47.725u and dissolution enabled. On the final binary, the same Edit workflow succeeds with one closed output, 14 curves, one dissolved branch and a .160952105u estimate. The generated corner differs from the independent intersection by less than 1e−12u. Raw/dissolved toggles restore identical SVG, IDs and geometry; Escape restores exact captured source with no history/dirty change. One Apply, SVG Save, exact Undo/Redo and cold reopen preserve the original and generated authoritative geometry/modes/IDs.

[![Saved concave outset in Edit mode](native-outset-saved.png)](native-outset-saved.png)

[Before: exact wall](native-before-wall.png) · [Saved SVG example](outset-saved.svg). Validation uses copies; the two original user SVGs remain byte-identical.

The exact [local AppImage](../../../../dist/offset-outset-20261030/Bezziator-0.1.0-x86_64.AppImage), SHA256 `3d202a74fd49b7fc15ba48cbf278ab7df93604f8246c7b6890156bf41e65726a`, also passes raw→dissolved +47.725u, Settings/Back, Apply, Edit, Save and exact cold reopen at dark18pt/600×800. [Build information](../../../../dist/offset-outset-20261030/build-info.json) records 133 matching source hashes; artifact/checksums match.

[![Packaged dark narrow editing](package-dark-edit.png)](package-dark-edit.png)

All 11 recorded private test PIDs are absent and the compositor socket was removed on shutdown. The 60 archived files and three root artwork files also retain their recorded hashes. This is scoped automated Sway/pixman evidence, not GNOME/Mutter, hardware or human acceptance. No installation replacement or publication occurred.
