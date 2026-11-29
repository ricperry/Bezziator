# Final local workflow and package qualification — 2026-11-28

This follow-up closes concrete gaps in the first stabilization pass. It is local implementation and bounded technical qualification, not publication or human acceptance. The [earlier evidence](README.md) retains the long-ID, keyboard/Orca, arc-bound and stale-preview checks.

The later [exact native-curve correction](exact-native-arcs.md) supersedes this artifact's arc-conversion prerequisite and records the rebuilt packages. The tests and hashes below remain attributed to their specific earlier artifacts. The user subsequently confirmed precise physical placement on their usual desktop using the named tracing SVG and this report's AppImage (`d797b2ac…`); that specific criterion passed. It is not retrospectively attributed to a newer build.

## What changed

Common live SVG text now renders using one cached installed-font database, with installed generic-family fallbacks. Embedded PNG/JPEG/WebP resources can preview within byte, dimension and aggregate pixel limits; linked resources and nested SVG images remain source-preserved and explicitly limited. The actual mixed fixture exercises PNG and live text. Text/image authoring and universal font/CSS fidelity are not claimed.

Rejected additive import now offers an explicit **Import paths only** choice where an independently supported subset passes the existing import grammar and dependency checks. The review names every omitted complete subtree, leaves the input file unchanged and imports as one undo. Stylesheet influence, unsafe ancestors and unresolved resource dependencies still block the subset. **Open source SVG** retains the complete artwork through the normal dirty-document decision.

Actual Flatpak qualification exposed two file integration bugs. A chooser grant can contain the platform's document-portal root symlink, which the general route guard correctly rejects for ordinary paths. Chooser results now consult the authenticated Documents.GetMountPoint reply and require its canonical target to be the sandbox's per-app FUSE view; exactly one grant and filename can resolve. The read-only, filename-dependent `user.document-portal.host-path` xattr is transport metadata, excluded only on verified per-app FUSE descriptors. Ordinary files retain even the same-named user attribute. Other symlinks, metadata, conflict, staging, fsync, rename and verified-savepoint rules remain intact. Conflict Cancel now clears the misleading “Saving…” readout.

The AppImage pairs its bundled Fontconfig library with matching SDK configuration, excluding sandbox-only Flatpak font bindings. Installed font files remain visible. The canonical shared theme/save-dialog sources are mirrored without increasing the GTK 4.12 linked minimum.

## Actual workflows

The new [mixed-visible SVG](../../../../fixtures/stabilization/mixed-visible.svg) is a local synthetic CC0 fixture with live lettering, an embedded colored illustration, a cubic path and a mixed line/arc path. No user artwork was changed.

- Private GNOME/Mutter native flow: Open, select arc owner, review/confirm bounded arc conversion, numeric node Move, Save, pointer press/motion/release node drag, Save and Undo. Undo restored the complete original source bytes. Title, foreign credit metadata, live text and embedded image source spans remain exact in native numeric/physical and both package saves.
- Real AppImage: cold process start, mixed artwork visible, numeric node edit, existing-file Save, exact host-byte verification and a fresh process reopening the same source with history 0 and a clean savepoint. Live private GNOME light/dark preferences and keyboard focus were inspected. Final package app logs for this flow contain no warnings.
- Real Flatpak: actual GTK portal chooser Open with no artwork-directory grant, node edit, existing-file atomic Save through the genuine per-app grant, host-byte verification and clean fresh-process reopen. An independent external SVG change refused Save; Cancel preserved the external bytes and unsaved edits. The final status reads “Save canceled · destination was not overwritten”. Light/dark preference and focus checks used the private GNOME session.
- The explicit subset choice was exercised through the real GNOME file chooser: metadata, lettering and image omissions were reviewed, two paths imported as one undo, then Undo restored the exact complete saved document.
- Inkscape **1.4.4** independently loaded and rendered the native-saved numeric, physical, AppImage and Undo documents. Lettering/image regions are pixel-identical to its own original render; the native Undo document's complete independent PNG is identical to the original. Its actual GUI shows the converted path's editable nodes alongside the live text and embedded image. A native Inkscape node nudge/Undo was observed; equality of the entire GUI/selection raster is not asserted.

The private runtime's nonstandard `/tmp/...` prefix differs from Flatpak's sandbox runtime. The test launcher aliases only the real per-app document view at the authenticated portal prefix, without granting artwork directories. Initial missing-route/symlink and virtual-xattr failures are retained as diagnostics; they are not counted as passing flows. The alias is test-only and is not shipped. Current qualification covers existing-file portal Save, not every Save As/portal/platform combination.

## Release responsiveness

The earlier roughly 113 ms figure was from the debug build. A representative optimized tracing document already materializes the authoritative source/session preview in a few milliseconds; further deferred-source/session changes were not warranted. Session truth, Undo and exact cancellation remain unchanged.

Controlled release order was final/base/base/final. All four runs drew 64 burst motion frames, observed all 48 settled geometry changes, and had median changed-frame capture times of **32.55 / 32.68 / 32.70 / 32.58 ms**. Median native draw work was **2.87–2.95 ms**. An earlier 66.2 ms capture outlier is retained rather than hidden; capture includes compositor cadence and the capture process.

The **exact final shipped optimized ELF** was then replayed separately: **120 scheduled motion events, 65 burst frames including the initial frame, median draw 2.969 ms, 12/12 visible changes and median send-to-changed-capture 32.794 ms**. Its SHA256 is `c3ed89f6c8a5350957862e40c4de01b9ae10ab326d690b8b75d8df1591f3680c`. These are private Sway/Cairo software-frame observations, excluding physical input and physical display presentation. They establish neither universal frame rate nor a new speedup from the visibility/file fixes.

## Final artifacts and checks

Both artifacts were built from a frozen current-source copy in GNOME SDK 50. All **153 recorded source hashes** match the checkout, including canonical shared theme/save-dialog files. Artifacts remain local under `target/validation/stabilization-20261128/release-followup/package-source/dist/`.

| Artifact | SHA256 |
| --- | --- |
| AppImage | `d797b2aca58bf79af2a147d5a2cba97e5f2579d05536c214c52f67d861d59a81` |
| Flatpak | `3d203a97b8c215ab2a5d45cc8db06305ca51c6a48b5bee2f6f8ce19ce9f005aa` |

**441 offline workspace tests**, strict Clippy, format, workspace build and diff checks pass. Focused tests cover rendered text/image pixels and image admission limits, subset source/dependency guards, portal root-only resolution, ordinary symlink/hardlink protection, exact ordinary xattr/ACL preservation, cancel/conflict and publication verification. Package SDK builds pass separately.

Raw records remain local under `target/validation/stabilization-20261128/release-followup/`, including `preservation-final.json`, `package-source-check-final.json`, `gnome/`, `inkscape/` and build/test logs. Paired release receipts are in the sibling suite's `target/validation/qualification-20261128/bezziator/paired-release-results.json`; exact shipped replay is `latency-qjnve8pt`. All owned GUI processes are absent; the private Wayland socket and stale owned GVFS mount are gone.

This qualifies x86_64 Fedora, headless private GNOME/Mutter 51.1 and current Flatpak 1.18/SDK 50 behavior at scale 1, with the additional exact-package and Pen checks below. It does not establish a personal-desktop run, physical AMD presentation/audio, 2× scaling, human usability, exhaustive SVG fidelity or other distributions. No commit, personal installation replacement, external delivery or publication occurred; the Flatpak installation used only a disposable profile.

[![Common mixed SVG is visible](qualified-mixed-visible.png)](qualified-mixed-visible.png)

[![Review explicit path subset](qualified-subset-review.png)](qualified-subset-review.png)

[![Final AppImage follows dark preference and focus](qualified-appimage-dark-focus.png)](qualified-appimage-dark-focus.png)

[![Final Flatpak saved through its genuine grant](qualified-flatpak-saved.png)](qualified-flatpak-saved.png)

[![Conflict cancellation preserves edits and external file](qualified-flatpak-conflict.png)](qualified-flatpak-conflict.png)

[![Independent Inkscape editable nodes and preserved artwork](qualified-inkscape-nodes.png)](qualified-inkscape-nodes.png)

## Resumed four-issue review

The resumed audit found two evidence gaps: the earlier long-ID capture had no live Pen draft, and the two packages had not each completed the same combined tracing/arc/Undo sequence. These were filled using the unchanged frozen artifacts above. All 153 recorded source hashes and both package hashes were rechecked afterward; there were no product changes in this review.

| Original issue | Current evidence and scope |
| --- | --- |
| Mixed path/text/image, subset import and mixed line/arc editing | Common live text and embedded PNG preview visibly together with editable paths and the owned tracing reference. The earlier genuine GNOME chooser subset review imports only the explicitly reviewed supported paths as one Undo. Both final packages now independently convert the line/arc owner, edit numerically, save, Undo to the exact original source and cold-reopen the saved edit under GNOME/Mutter. |
| Long unbroken XML ID during a Pen draft | Actual final AppImage: live Pen continuation, 2 points, a 2,508-character unbroken ID, 600×900 private Sway output, normal text and genuinely rendered Sans 18 from the private Settings portal. The compact draft cue wraps; the full ID stays in its entry. Back-to-canvas, command search and the scrollable inspector remain visible. Native select-all/copy and AT-SPI Text both return the exact complete ID. |
| Complete screen-reader loop | Actual final AppImage and installed Flatpak, private Sway plus real Orca and silent Speech Dispatcher: select Path 6 / Node 2; hear X 450, Y 500 and **In Free / Out Free**; numeric Move 7,4; hear X 457, Y 504, the same handle modes and **Confirmed**, with one revision. This verifies generated speech content and keyboard operation; it is not human listening or physical audio acceptance. |
| Renderer blocking during tracing | Exact shipped optimized ELF has median native draw work 2.969 ms and median virtual-input-to-changed-capture 32.794 ms, with 12/12 visible changes and 65 burst frames including the initial frame. The matched GNOME package replays below verify immediate moving geometry/handles over the retained reference and stationary vectors, followed by settled paint, exact cancellation and Undo. They are functional checks, not a new GNOME latency benchmark. |

The Pen capture specifically contains `drawing.method=Pen`, `continuation=Some(End)` and `points=2`, with history/revision 0. Two earlier large-text harness attempts still rendered at the default font and are excluded. The counted screenshot visibly uses the enlarged font; clipboard and accessibility readback independently verify all 2,508 characters. This closes the live-draft case without treating a static inspector capture as equivalent.

[![Live Pen continuation at 600 by 900 pixels with enlarged text: compact draft instructions wrap above the full selectable XML ID, with Back to canvas and inspector controls visible](review-pen-draft-18pt.png)](review-pen-draft-18pt.png)

### Matched final-package GNOME workflow

Each exact package opened its own copy of the same representative 1024-pixel tracing SVG with six existing paths, the owned raster reference, common live lettering, an embedded colored illustration and an added mixed line/arc owner. Both used a private GNOME/Mutter **51.1** session at 1440×1000, Cairo GTK rendering, 1× scaling and the same view. Input came from Mutter's native virtual seat. Screenshots were made with GNOME's built-in Shift+Print shortcut. This is separate from the additional Sway repetition and the timed Sway release replay.

Each package independently completed:

1. Select Path 7, inspect the arc conversion review (one arc → four cubics, certified deviation ≤ 0.04044180 document units at tolerance 0.1), confirm, then numerically move its first node by 7,4 and Save: two Undo steps.
2. Undo twice: the **entire original SVG bytes** return exactly. Redo twice and Save.
3. Select the red trace's middle node at 450,500; send a native virtual pointer press, several motion events and release: one additional Undo step. Its current geometry and handles follow the motion over the still-visible reference, lettering, image and stationary vector paths.
4. Undo the drag: exact prior saved SVG bytes return. Redo and Save. Start another modal Move, move, then Escape: exact saved geometry/source and revision 3 return, with no dirty change.
5. Stop that package process and start a fresh one opening the saved SVG: exact saved bytes, history 0, revision 0 and a clean savepoint.

The two GNOME package outputs are byte-identical: SHA256 `64a61a565e44bfac8ac848ee45ca89eba70b1e01e8cef9e18ae0885329e59169`. The review copies use an explicit test-directory sandbox grant for this matched functional sequence; the earlier genuine portal-grant Save/conflict proof remains a separate check. No broad artwork grant is represented as a portal test.

Matched reference-artwork captures are retained only in the local raw records and are excluded from this public source payload. The synthetic [exact native-arc proof](exact-native-arcs.md) remains available for direct overlay/difference inspection.

### Independent SVG round trip and receipts

Inkscape **1.4.4** independently parsed and rendered each GNOME package's saved and Undo documents. Each Undo PNG is pixel-identical to its own original page. Live lettering and embedded-image regions are pixel-identical between its original and edited renders. The corresponding SVG text, image/reference attributes and metadata are retained, and the converted arc owner contains cubic segments. These comparisons use Inkscape against itself; they do not assert universal preview/font parity between renderers.

The actual isolated GNOME Inkscape GUI opened the identical saved package output and displayed the converted path's editable nodes alongside the preserved mixed artwork. A native virtual Right-key nudge changed that path; Ctrl+Z restored its exact complete `d` value. Exporting the actual active GUI document after Undo, reopening it independently and rendering it produced the same complete PNG as the package-saved document. The saved package files were not overwritten by this probe.

Raw local receipts are under `target/validation/stabilization-20261128/review-completion/`: `freeze-check.json`, `pen-receipt.json`, `package-flows.json`, `gnome/package-flows.json`, `gnome/inkscape/gui-edit-undo.json`, the matching captures and input/process records. Final-package speech receipts are in the sibling suite at `target/validation/review-20261128/bezziator-orca/orca-packages.json`. All owned Sway/GNOME/virtual-input/app processes and display sockets are gone; the stale private GVFS mount was unmounted.

### Physical artist review scope

The user subsequently confirmed precise placement on the earlier named tracing AppImage, as attributed above. Further artistic judgment remains separate from engineering equality. For the current exact route, select a mixed path, Tab to Edit Mode and move an independent line/cubic node directly while native arcs stay fixed. The synthetic exact-arc proof provides overlay/difference inspection. Optional cubic approximation is a deliberate shape-changing command, not the default route or a substitute for exactness. Native shared arc/quadratic endpoints remain explicitly fixed. No new physical/human judgment is inferred from automated replay.
