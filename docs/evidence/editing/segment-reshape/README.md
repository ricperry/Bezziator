# Fixed-endpoint segment reshape

In Edit Mode, directly click/drag a segment’s interior; no target-type filter is needed. Only the grabbed segment bends; its endpoints stay fixed. Other preselected refs remain selected. **G** still moves segment endpoints normally.

Use F3 → **Reshape Selected Segments** to bend every selected segment at its midpoint. This batch action requires a segment-only selection. Numeric Move components, X/Y axes and Shift pointer precision apply. Enter confirms the keyboard action; releasing confirms a direct drag. Esc cancels exactly.

Nonzero Line reshape explicitly creates cubic controls before bending. Grabs outside the interior 5%–95% parameter range are rejected. Q/Arc/literal-Z seams are not implicitly converted. Native handle modes remain active: dependent constrained opposite handles may move, and incompatible requests reject atomically. Zero input preserves original source without conversion.

Format, **162 tests**, strict Clippy and build pass. Brief private Sway/software-Wayland checks covered direct drag/cancel without held-drag restart, stable viewport, one commit/Save/undo/redo, numeric batch on all targets including Line, cold reopen, F3 cancel and zero no-op. Normal light and dark 18pt 600×800 were inspected. Both apps exited normally; all 12 owned helper PIDs and private sockets were absent in the launch namespace. These are bounded workflow checks, not full-goal or general desktop acceptance.

Synthetic GPL-3.0-or-later fixture: [before.svg](before.svg) → actual saved [after.svg](after.svg).

[![Numeric batch reshape](numeric-batch.png)](numeric-batch.png)

[![Dark narrow reshape](dark-narrow.png)](dark-narrow.png)
