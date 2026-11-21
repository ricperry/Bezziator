# Tracing reference

Open **Tracing reference** in the inspector or use F3. **Load / Replace Tracing Reference** accepts PNG/JPEG/WebP and embeds a canonical PNG behind paths. New images fit80% of the page, shown/locked at60% opacity; replacement retains pose, opacity, visibility and lock.

Show/unlock, then **Adjust Tracing Reference**. Canvas **G/R/S** moves, rotates and positively uniformly scales about the image center; numeric Move/axes, Shift precision and continuous pointer wrapping work without changing path selection. Enter/LMB confirms once; Esc/RMB cancels. Idle Esc or Select/Pen exits Adjust. Properties/removal are undoable. Native opacity Enter/Tab/text undo remains native; **Apply opacity** commits once.

Input limits:16MiB,16MP/16384px per side,8MiB canonical PNG. Ambiguous/invalid owned state rejects changes; unmanaged images remain preserved and unloaded. Existing group/style stacking is retained, not universally rearranged.

Format, **351 tests**, strict Clippy and build pass. Private Sway evidence is incremental: f408 normal 1440×1000 checked PNG layering/lock, numeric transforms, path/drawing mode exits and Save/undo/redo. 8f15 dark 18pt 600×800 checked native opacity fields, bad-PNG preservation, JPEG/WebP replacement, remove/hide/lock, Save As and exact source/history. Final253 checked fractional multiwrap/reverse/exact closed-return no-ops for reference and paths, precision, changed Move/Save/undo/redo and cold reopen with exact payload/pose/properties/path modes; Adjust reset transiently. JSON scalar roundtrip and logical-delta accumulation fixes retain strict agreement.

At 600×800/18pt the native fallback file chooser clipped horizontally; Ctrl+L/keyboard activation remained usable. Five apps exited normally;all20 known PIDs were absent. Three stale private sockets remain ignored; no deletion attempted. No GNOME/Mutter or full-goal acceptance claim.

[Before](before.svg) · [Actual saved SVG with embedded reference](after.svg). Synthetic examples are GPL-3.0-or-later.

[![Final normal reference](reference-final-normal.png)](reference-final-normal.png)

[![Narrow tracing controls](reference-controls-narrow-clear.png)](reference-controls-narrow-clear.png)
