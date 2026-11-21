# R3A native file foundation evidence

The bounded R3A technical file foundation is complete. [Manifest](manifest.json) records81 passing assertions,43 selected actual captures and11 native/source file observations on unchanged executable `96e7e22f9e919fc776ca89c5804f3b4d113aca7fee82122be395d7683c233218`. R3 overall remains in progress; no human acceptance or whole-goal completion is recorded.

The [original manifest](manifest.original.json) is retained byte-for-byte, SHA-256 `5996595af1aae57ecdbb337f12ea1d390aa6a6e4d4f466886e64684000230219`. Its relative capture/native-file paths retain one consistent mapping here. The portable manifest records the original `/tmp` root and copied-path provenance. Recorded native file paths inside event states remain historical observations, not live destinations to reuse.

Actual native coverage:

- Clean untitled Save, new mode0600 output, normal Save/checkpoint and saved-revision undo/redo.
- Dirty New/Open/Close Cancel/Discard/Save and canceled Save continuations; failed Save prevents the pending replacement/close.
- Malformed, oversize and unreadable Open preserve source/history/selection/location; real EACCES Save preserves the old file and dirty state.
- Save As new publication, native overwrite Cancel/Replace, safe cross-folder output, blocked relative-resource relocation and allowed same-folder output.
- External content edits, deletion and identical-byte inode replacement produce conflicts; Cancel, protected Reload and Save As recovery retain the intended state.
- G and provisional Pen cancel before file dialogs; one busy file owner resists reentrant shortcuts. Settled native Entry typing, text undo and Tab retain document state and focus.
- Light11pt and dark18pt, including600×800 main windows centered on a1440×1000 private output. GTK dialogs use a wider platform minimum and fit that monitor; this is not a600px-monitor result.

These native observations complement the76 passing workspace tests and format/strict Clippy/full-build evidence already retained in the [initial file foundation](../README.md) and [preliminary run](../preliminary/README.md). The latter records the Save As accelerator specifically; F3 drives the later publication cases. No source changed during either native series. R0–R2 and the earlier preliminary/source-check manifests remain frozen historical evidence.

The11 files under `native_file_observations` are actual files read/written during the run, not `document.svg` evidence diagnostics. Final snapshots may differ from earlier event states after later saves/external edits; use the ordered event indices. `state.json`/source hashes in the event stream describe application memory, including provisional previews. Only committed post-cancel observations establish restoration; diagnostics do not substitute for native Save output.

`artifact-index.json` binds92 original/copied artifacts. Run `python3 docs/evidence/r3/file-foundation/native-workflows/audit.py` from the repository root for a portable integrity check: it verifies that index, all43 selected capture hashes,11 native-file hashes and50 event-backed assertions. It reports81 originally recorded assertions without pretending to rerun the GUI, old process checks or protected-file baseline. [Checksums](checks.sha256) also bind the index, audit and this guide.

The retained `verify_evidence.py` is the original frozen-run generator. It successfully reproduced all81 assertions against the ordered original logs, current private files, stopped processes, original protected baseline and frozen binary before copying. It depends on that original `/tmp` tree and binary; it is not promised runnable after cleanup or R3B changes. Do not execute it in this retained evidence directory: it would generate a manifest for a different root. The portable audit has no such dependency.

Only bounded artifacts were copied: selected captures/native files, logs, eight case app logs, explicit external/resize actions, isolation/cleanup receipts and original owned launch/input/accessibility tools/configuration. No binary, cache, runtime sockets or `__pycache__` was copied. [Excluded inputs](excluded-inputs.json) record the32MiB+1 oversize file's observed streamed hash/size/mode and the mode000 input's size/mode plus expected generator-derived hash; its unreadable contents were not reopened or permissions changed. The retained `prepare-bezziator-r3-files.py` can generate fresh disposable original inputs after adjusting historical helper paths. It must not recreate or overwrite the recorded root.

[Compositor](cleanup.json), [input](input-cleanup.json) and [registry](registry-cleanup.json) receipts record owned shutdown. The parent reports164 protected files unchanged. This was a verified private Sway/pixman/DBus/XDG session with local GIO VFS/Unix volume monitor; no personal desktop/browser was controlled. Actual native Close was exercised, unlike the earlier preliminary harness stop.

Logs retain private accessibility/portal-setting warnings and GTK tree-model critical messages after premature chooser path injection. Settled retry produced the claimed oversize error. An immediate post-dialog typing miss was likewise retried after teardown; settled Entry text/undo/Tab results are retained. These are not zero-warning, portal or GNOME/Mutter acceptance claims. Selected captures omit those early/tool-input states. Exact timing between the UTC supervisor log and non-timestamped virtual-input log is not inferred.

Representative inspected captures: [permission error](captures/close-save-permission-failure.png), [resource relocation protection](captures/relative-resource-relocation-blocked.png), [large-text narrow main window with native chooser](captures/dark-large-narrow-open-chooser.png), and [native field text undo](captures/settled-native-entry-undo.png). Full metadata/LPE/conversion/export and Inkscape round-trip work remain R3 obligations; R4–R6 remain open. Original fixtures, scripts and captures are GPL-3.0-or-later Bezziator work, without copied user artwork or upstream assets.
