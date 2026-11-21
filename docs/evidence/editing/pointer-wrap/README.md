# Continuous canvas pointer wrapping

During canvas **G/R/S**, direct Move/segment Reshape and Pen handle drags, the cursor wraps to the opposite canvas edge while the accumulated edit position continues across repeated edges, overshoot and reverse motion. Shift precision, axes, snapping and numeric input keep their existing behavior. Numeric values remain fixed while the pointer moves.

**Enter/LMB/release** confirms as appropriate to the tool; **Esc/RMB** cancels. Pending relative samples are included before confirmation. Pen release confirms its control phase; Enter finishes confirmed drawing as one edit. Internal footer reflow updates the wrapped cursor bounds without resetting movement. Genuine focus loss or window resize cancels safely. Text fields, dialogs, ordinary navigation and selection boxes never wrap.

This uses compositor-granted Wayland pointer locking and relative motion; hardware cursor hiding starts only after grant. Unavailable/denied capture retains bounded motion with a footer marker and tooltip reason. No X11 backend or universal GNOME/Mutter claim is made.

Format, **333 tests**, strict Clippy and build pass. Private Sway evidence is incremental: normal1440×1000 on9ac verified two-axis multiwrap/reverse/precision/numeric/cancel, full-turn rotation, signed scale, final-motion release, actual Save/undo/redo, fresh-gesture baseline and focus/resize cancellation. Final8d changed only successful direct-release status; dark18pt600×800 verified reflow continuity, fixed-endpoint wrapped Reshape, exact cancel/zero no-op and correct applied status. Pen verified two-axis wrap/reverse, final release motion, one-entry Save/undo/redo and saved IDs/modes. Saved Pen cold-reopened clean with exact source, authored IDs/modes and geometry. All four apps exited normally; all21 known processes were absent. Three stale private sockets remain in ignored target; no deletion was attempted. These are affected native workflows, not full-goal acceptance.

[Before](before.svg) · [Saved Move](moved.svg) · [Saved Reshape](reshaped.svg) · [Saved Pen](pen.svg). Synthetic examples are GPL-3.0-or-later.

[![Wrapped Move](move-wrap-normal.png)](move-wrap-normal.png)

[![Narrow wrapped Reshape](reshape-wrap-narrow.png)](reshape-wrap-narrow.png)
