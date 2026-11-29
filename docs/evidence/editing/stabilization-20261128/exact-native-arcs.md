# Exact native-curve editing — 2026-11-28

The prior conversion-first route did not satisfy exact shape preservation. An ordinary cubic cannot represent a general SVG elliptical arc exactly. This correction makes native curve retention the default workflow and leaves approximation as a separate, explicitly shape-changing command.

## Authority and behavior

Select a mixed path and press Tab to enter node editing. Independent line/cubic nodes and actual cubic handles support ordinary numeric Move/Rotate/Scale and pointer dragging. Native arcs keep their radii, rotation, large/sweep flags, adjacency and both endpoint coordinates under the original local-to-document transform. Native quadratic Q/T segments keep their control and endpoint geometry too, including reflected T controls. Entering node editing, inspection and no-edit Save do not change source or geometry.

Shared native arc/quadratic endpoints are labelled **position fixed** and reject partial transforms, including proportional influence reaching them. An actual cubic control on the other side of such an endpoint remains independently editable. Native arc/quadratic endpoint authoring is not implemented by this route. Whole-object affine edits remain deliberate whole-artwork transforms. Existing source, foreign-mode, topology and fitting guards stay in force.

Session owns target expansion, preview, cancellation and Undo. After ordinary handle regeneration, a linear pass over aligned validated topology compares every protected native segment definition and both endpoints. The SVG writer then preserves command spans wherever their resolved geometry remains correct and reparses the staged result before publishing. Relative/absolute A/a, radii correction, rotations/flags, closed subpaths and dependent relative/smooth commands retain their defining geometry. No preview polyline or fitted cubic becomes document truth.

The optional **Convert arcs to cubics (approximate)…** command explicitly says that it changes shape and is not required for the exact workflow. Its tolerance and old bounded approximation tests describe an optional approximation, not equality.

## Verification and frozen artifacts

All **449 offline workspace tests**, strict workspace Clippy, format and diff checks pass. Seven focused native-curve tests cover no-edit entry/Save/reopen, line-node Move/Rotate/Scale, exact cancel/Undo/Redo, unchanged source spans, every arc flag pair, zero axes/coincident endpoints, SVG radius correction, transformed closed compounds, cubic controls at fixed endpoints, mixed A+Q+T reflection and a 512-arc sanity case. A separate readout test verifies the endpoint constraint label without changing ordinary coordinate/handle-mode speech.

New local artifacts are in `target/validation/stabilization-20261128/exact-native-arcs/package-source/dist/`, built through the normal offline GNOME SDK 50 recipe. Their optimized payload SHA256 is `5e9cf0a6614b33abec53eccc64b73d6945217d9af221e915248e143ec80c59e1`.

| Artifact | SHA256 |
| --- | --- |
| AppImage | `b9838df6e95f67a6135b3c5503e42b0870008bdb300379b079e5bbd53fa19dfb` |
| Flatpak | `c3b4f36beac9669f6356ce3f4d333b74ba3a12cfa3be5b6f5e6a35a5051fbd8b` |

Both exact packages completed the affected workflow in a closed private Fedora GNOME/Mutter **51.1** session at 1440×1000, scale 1, with Cairo GTK rendering and Mutter native virtual input. Screenshots use GNOME's built-in Shift+Print. The independent fixture contains three native elliptical arcs, relative/absolute commands, a nonuniform affine transform, a closed second subpath and an arc whose SVG radii need automatic scaling.

| Check, repeated in AppImage and Flatpak | Result |
| --- | --- |
| Select path → Tab → Edit Mode → Save | Entire SVG bytes unchanged; history/revision 0. |
| Select its independent second node, request document-space Move 7,4 → confirm → Save | One revision; actual host bytes equal current document. Local node (69,76) becomes (76.41619697419162,78.97636705230892), consistent with the original affine and floating-point envelope. Only its two attached lines change. |
| Undo → Save, then Redo → Save | Undo restores the entire original SVG bytes; Redo restores the exact edited bytes. |
| Select a shared arc endpoint → G | Readout says position fixed; transform refuses before capture. No source/revision change. |
| Another independent Move → motion → Escape | Exact saved geometry/source, revision and clean savepoint return. |
| Stop process → fresh package process → open saved edit | Exact edited bytes, history/revision 0, clean savepoint. |
| Independent node press → several pointer motions → release → Save | One revision; native arcs retained. Both packages produce the same numeric-edit bytes and the same pointer-edit bytes. Pointer Undo restores the original source. |

The first AppImage harness attempt did not enter Edit Mode because its virtual seat had not focused the app; it stayed at history 0 and is excluded. Passing entry/edit files and screenshots are explicitly marked verified. The package checks use an explicit test-directory Flatpak grant; the earlier genuine portal-grant Save/conflict qualification remains separate.

## Inspect equality directly

Open the self-contained [interactive arc overlay and difference proof](arc-comparison.html). It includes registered overlay, horizontal scrub (including touch), changed-pixel mask and 100% zoom. It compares the actual package files with the source and retains the old optional cubic approximation as a visibly different case. The viewer was checked at desktop/mobile sizes and with an actual mobile touch-event scrub.

Independent Inkscape **1.4.4** rendering at 2560×1680 gives:

| Compared content | Changed RGBA pixels |
| --- | --- |
| Complete SVG after Edit Mode entry/no-edit Save | **0 / 4,300,800** |
| All three native arcs after the numeric node edit | **0 / 4,300,800** |
| All three native arcs after the pointer node edit | **0 / 4,300,800** |
| Complete SVG after the intentional numeric line-node edit | 6,076, confined to the two attached lines |
| Complete SVG after the intentional pointer line-node edit | 7,820, confined to the two attached lines |

Both package outputs independently match. The independent parser found the same three raw A/a commands, all five ellipse values/flags and start/end coordinates, under the unchanged document transform. All other source segments are identical; the numeric SVG changes only the moved L command's two values and leading space. This is exact native-arc preservation, rather than an approximation accepted by visual similarity. Undo additionally restores the complete original source bytes. The old optional cubic case has 1,797 changed pixels at its different 3200×2400 render size and is not an exact result.

[![GNOME AppImage editing the independent second node of a native mixed arc path, with all arcs still native and one saved edit](exact-appimage-exact-edited-verified.png)](exact-appimage-exact-edited-verified.png)

[![The same saved independent-node edit in the rebuilt Flatpak under GNOME](exact-flatpak-exact-edited-verified.png)](exact-flatpak-exact-edited-verified.png)

[![A shared native arc endpoint is labelled position fixed; attempting Move reports that no curve changed](exact-appimage-exact-fixed-endpoint.png)](exact-appimage-exact-fixed-endpoint.png)

## Transient feedback and regression scope

The orange dashed current-path overlay is temporary display feedback while full SVG paint is pending. Its arc display uses the existing sampled outline; it is not exported, serialized or substituted for native geometry. Settled paint uses the complete SVG. A real virtual-pointer press/motion/release was captured on this mixed path in both packages; the dashed orange feedback returns to normal purple SVG paint without an obvious arc-position jump in the inspected pair. Background pixels remain the same. This observation is bounded visual evidence, not a new assertion of pixel-identical Cairo/SVG rasterization during the overlay.

[![During pointer motion the orange sampled display outline and live node follow the pointer, with the native source remaining authoritative](exact-appimage-arc-pointer-during.png)](exact-appimage-arc-pointer-during.png)

[![After release the normal settled SVG paint returns at the current geometry, with the retained native arcs in their original positions](exact-appimage-arc-pointer-settled.png)](exact-appimage-arc-pointer-settled.png)

The exact new AppImage's tracing replay observed **12/12** settled pointer changes at median **32.856 ms** virtual-input-to-captured-update, versus **32.794 ms** for the prior qualified build. This includes software compositor/capture cadence and is not physical input/display latency. Both exact new packages were also rechecked with real Orca: Path 6 / Node 2 spoke X 450, Y 500, **In Free / Out Free**, then X 457, Y 504, the same handle modes and **Confirmed**, with one revision.

Raw package/source/GUI records remain in `target/validation/stabilization-20261128/exact-native-arcs/`, especially `package-qa.json`, `freeze-check.json`, `cleanup-audit.json` and `gnome/cases/{appimage-arc,flatpak-arc}/`. All 153 recorded package inputs match the current tree and both artifact checksums were verified again after QA. Independent parameter/render records are in the sibling suite's `target/validation/review-20261128/bezz-exact/{entered,edited,isolated,pointer}/`; current speech/tracing receipts are `bezz-exact/orca/{orca-packages,tracing}.json`. The portable viewer embeds only generated synthetic fixtures and its comparison images. All owned GUI/input/app processes and the private Wayland socket are gone; no private runtime mounts remain. No commit, publication or personal installation replacement occurred.

## Physical placement attribution

The user reported “placement feels precise” on their usual desktop with the named tracing SVG and the earlier AppImage SHA256 `d797b2aca58bf79af2a147d5a2cba97e5f2579d05536c214c52f67d861d59a81`. That physical placement criterion passed for that artifact. New-build tracing regression checks are separate engineering evidence; the user's observation is not silently reassigned to a different executable or to native-arc endpoint editing.
