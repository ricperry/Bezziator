# Focused workflow stabilization — 2026-11-28

The authorized priorities were mixed SVG editing, long-ID layout, a complete keyboard/Orca node-move loop, and measured pointer responsiveness. This is local source work; no release, publication or broad platform acceptance is implied.

The [final qualification follow-up](qualification.md) adds actual text/embedded-image preview, reviewed subset import, genuine Flatpak portal Save, release measurements and final local packages.

The later [exact native-curve correction](exact-native-arcs.md) supersedes this first pass's conversion prerequisite. Ordinary mixed-path node editing now retains native arcs and quadratics exactly; cubic arc approximation is optional and shape-changing. The earlier approximation measurements below are historical evidence for that optional command, not acceptance of exact shape preservation.

## Result and checks

- Mixed artwork uses source-preserving Open. A rejected additive import offers **Open source SVG** through the ordinary dirty-document decision. This initial pass still required whole-owner curve conversion for node transforms; the later exact native-curve correction removes that prerequisite for independent line/cubic nodes and handles.
- Explicit **Convert arcs to cubics** reviews tolerance, centerline bound and segment count. Cancel preserves exact source; confirmation is one undo entry. Endpoints, retained identities, compound structure, transforms and unrelated SVG content remain retained. Arc parameters are replaced and painted stroke/marker identity is not certified.
- The inspector separates its compact selection summary from a read-only native XML-ID field. A 2508-character ID fits normal and dark 18pt wide/narrow layouts; AT-SPI Text returned its complete original value, and native Ctrl+A selected the field text.
- Page Down / Page Up selects paths or scoped nodes. Coordinates and handle modes are exposed in a selectable readout; F4 repeats it. Modern GTK sends concise announcements without changing the canvas description. GTK 4.12 remains the linked minimum; its focusable-readout fallback was implemented, while actual speech checks used GTK 4.24.2.
- Raster work uses one asynchronous worker and immutable snapshots. Static backdrop identity includes all source outside excluded active paths, visibility, reference content and a document epoch. Current geometry/handles render immediately over the backdrop. On a cold backdrop the validated tracing image and current vector outlines remain available. Full SVG appearance settles after confirmation. Old source/visibility/document results cannot publish; failed current paint clears affected caches and is reported.
- Modal Move accumulates every sample in the existing linear/precision epochs and materializes only the newest source preview per frame. Keyboard input, Enter and release retain synchronous final-coordinate handling. Rotate and other path-dependent tools retain their ordered update path.

Format, **437 offline workspace tests**, strict Clippy, build and diff checks pass. Final executable SHA-256: `17393a5b9126f2d54eeab4b52517676bc7e6fd3c3e91affb3372bc744d504aec`.

## Native and independent evidence

The synthetic [mixed source](../../../../fixtures/stabilization/mixed-editing.svg) was opened and saved without edits, then edited and saved through the application. Text/image payloads remained exact. A line/arc path received a Cancel-first arc review, one confirmed conversion, editable nodes and native Save. Rejected additive import recovered to the exact complete source with clean history. Original user artwork was unchanged.

Actual private Orca with silent Speech Dispatcher spoke node (450,500), Free handle modes and confirmed (457,504); automatic transitions were spoken once and F4 repeated only on request. This verifies generated speech text, not physical audio. The final binary independently passed pointer motion → Cancel with exact original source/history0/clean, followed by numeric Move → native Save with (457,504), history1/revision1/clean and unchanged owned-image XML. Settled paint had no updating label. A zero-size nonrenderable SVG cleared previous tracing/image/vector paint and reported unavailable appearance. Pure regressions cover pending old document/visibility results, failure caching, exact cancel, stale plans and final release.

Inkscape **1.4.4** independently rendered the actual native-saved converted SVG and a matching pre-conversion source at 3200×2400. Only the arc region differed: 1797/7680000 pixels (0.0234%); white-composited RGB mean absolute difference was 0.00151/255. Analytic quarter-ellipse and dense transformed/reflected/large/sweep regressions stay within the reported centerline bound. This is a practical numerical approximation check, not a formal transcendental interval-arithmetic certificate or painted-error guarantee.

## Pointer measurements

Matched debug production-path runs used the saved 1024px tracing image plus real vector paths and one selected middle node. They used private Sway/pixman, Cairo, WayVNC input, no document dumps, and an opt-in handled-pointer-event-to-draw probe. Independent framebuffer crops checked visible changes. These times exclude physical input hardware and physical display presentation.

| Observation | Before | Final |
| --- | --- | --- |
| Steady handled event to draw completion | about 985–1048ms | about 77–79ms |
| Independent changed-frame step | about 929–995ms | all 12 steps, 112–113ms |
| Initial visible-step timeouts | 4 of 12 | 0 of 12 |
| Synthetic 120-motion burst | one initial frame, then a large queued batch | 24 responsive frames accounting for 122 events including two initial events |

An intermediate asynchronous-raster build reduced draw work to roughly 29ms but still serialized/reparsed geometry for every queued motion before drawing. The bounded Move scheduling change resolves that remaining burst starvation. Final draw time includes once-per-frame geometry materialization (roughly 77–79ms), unlike the intermediate raster-only draw measurement. Early final-run draws overlapped the last regression checks; warmed steps and independent crops still show the improvement. This is evidence for the tested workload, not a universal frame-rate claim.

Raw records remain local under `target/validation/stabilization-20261128/`. Parent timing records are under the sibling CreatiatorSuite validation directory: `latency-g10_c1o3` (before), `latency-m7ze13px` / `latency-ade16eh6` (intermediate), and `latency-nz7yajjt` (final). Orca records include `screen-reader-lumi81j0`. Raw process/socket/environment records and the real tracing artwork remain excluded from publication. The early pending-Open attempt entered its chooser before location input was ready and is a harness diagnostic, not a passing native pending-Open claim; stale-epoch rejection has dedicated tests.

These checks do not establish GNOME/Mutter, physical AMD presentation, 2× scaling, physical audio, full screen-reader coverage or human acceptance. General SVG text/image authoring and universal preview fidelity remain outside this focused editor.

[![Recover a mixed SVG](mixed-import-recovery.png)](mixed-import-recovery.png)

[![Review explicit arc conversion](arc-review.png)](arc-review.png)

[![Edit converted arc nodes](arc-converted-edit.png)](arc-converted-edit.png)

[![Long ID at narrow size and large text](long-id-narrow.png)](long-id-narrow.png)
