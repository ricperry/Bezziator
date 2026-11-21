# R3C native compatibility-report evidence

[Browse the screenshots](review-images.md). All 33 captures are retained; 30 parent-inspected selections include explicitly preliminary/diagnostic images. Inspection alone is not a passing-workflow claim.

The bounded R3C technical increment is complete on final executable `862a02180687471469a439364ed6e2c30a85878cdef8009fe4214182a1b3f646`, with 119 tests (core 6, SVG 50, Session 42, app 21), format, strict Clippy and build independently passing. This is incremental evidence across three frozen builds, not every workflow repeated on the final build. R3 overall remains open.

| Build | Evidence role |
| --- | --- |
| 878bde | Preliminary report/search/Esc and actual 600×800/dark 18pt observations; verbose labels and missing opaque-path preview warning were corrected. |
| 08f364 | Revised human-readable report and opaque warning; search/filter/native clipboard, read-only dirty state, modal/file/WM-close exclusion, G/Pen cancellation. Its footer focus-return failure is diagnostic. |
| 862a02 | Only runtime change from 08 is footer focus-on-click=false. Actual native Entry return/text Undo, native menu, undo→report→redo, 652-element paging/search on a real 600×800 display at 18pt, shared guards, clipping/downsample/allocation failure observations and Save preservation. |

[Original manifest](manifest.json), SHA-256 `734a7ab2277725592ab1ae687c62d854bb5942cc9cdfcce79a2eb7067bcf7fe3`, is byte-exact. Its 126 allowlisted artifacts and the manifest itself are indexed in [artifact-index.json](artifact-index.json). Original relative paths map identically into this directory. Absolute paths inside frozen logs/recipes are provenance; original working fixtures, binaries, XDG/cache/runtime/socket/pycache trees were excluded. Original inputs and observed saves are the actual source snapshots; `cases/document.svg` and state.json remain diagnostics.

Retained facts: 169 ordered events, 52 state snapshots including diagnostics, 3 actual disk Save observations, 9 natural app exits with status 0, 17 known owned PIDs absent, private sockets removed, 761 protected files and 40 selected runtime inputs unchanged. No Inkscape render comparison pairs are part of R3C. The actual Save observations preserve all unrelated SVG content, including opaque/foreign payloads; the mixed fixture changes only the separately invoked object transform. The source report itself does not change source/history/checkpoint or create Edited/Converted/Dropped receipts.

Actual native evidence covers all-element/source locators, report/search/filter/page/close, native text clipboard/Undo/Tab, busy/file/WM-close exclusion, exact G/Pen cancellation, final native Entry focus restoration and text Undo, dirty/history preservation, shared guards and typed runtime preview findings. The 652-element source remains fully searchable; at most 50 rows are mounted. [Harness diagnostics](harness-diagnostics.json) distinguishes unsuitable focus attempts and earlier behavior from corrected proof. Warnings remain in logs; no zero-warning or approval-denial claim is made.

The final screenshot series includes an actual 600×800 private display, dark 18pt text, retained paging/Close controls and late-row search. This is private software Wayland/Sway/pixman/CPU evidence, not GNOME/Mutter, physical AMD, scale2, full screen-reader, measured performance, human acceptance or full-goal completion. An observed long generated active XML ID can crop/force the main inspector during Pen draft; [the capture](captures/mixed-pen-draft-08f364.png) records an R6 follow-up, with no source fix during closeout.

Portable checks, from any directory without the former `/tmp`, current source, binaries or live helpers:

```sh
python3 /absolute/path/to/native-workflows/audit.py
python3 /absolute/path/to/native-workflows/parent_observation_audit.py
(cd /absolute/path/to/native-workflows && sha256sum -c checks.sha256)
```

The first audit verifies all 127 indexed original files, 52 state-index/event correspondences, capture/native-file hashes and recorded receipts. The original parent audit passes 37 overlapping groups with additional XML/locator/permission/observation/focus/history assertions. Neither count is additive native acceptance; 52 snapshots are not 52 passing workflows. Both audits use only the Python standard library and retained files. Launch/parent-check/helper recipes are historical reproduction context, not a promise to replay stopped GUI sessions.

The original fixtures/recipes/probes are GPL-3.0-or-later project work; no user artwork or upstream implementation is copied. Operation receipts, Q/T conversion, LPE/Bake, exports and remaining R3/R4–R6 requirements stay open.
