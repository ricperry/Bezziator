# Constrained handle Move

In Edit Mode, select actual cubic handles and press **G** to Move. Press **G** again to toggle angle lock; **Shift+G** toggles fixed length. Switch locks without losing the entered numeric value or restarting the captured move. Mixed selections use ordinary Move.

Angle lock follows the original signed line through each handle’s anchor: crossing the anchor is allowed. Length lock follows a circle around its own anchor, preserving the captured document-space radius. A candidate exactly at the anchor retains the captured endpoint; collapsed handles stay unchanged. X/Y constrain input before projection. The readout shows the actual projected displacement.

F3 also offers **Move Handles Along Angle** and **Move Handles With Fixed Length**. Use **Enter** to confirm one undoable edit, or **Esc** to cancel exactly.

Format, **153 tests**, strict Clippy and build pass. Brief native checks covered toggles/numeric input, signed crossing, cancel, one commit, actual SVG Save, exact undo/redo, cold reopen and F3 cancellation. Captures use private Sway/software Wayland: normal light 1440×1000 and dark 18pt 600×800. Both apps exited normally; the launch-namespace check found all 12 owned helper PIDs and private sockets absent. This is scoped workflow evidence, not full-goal or general desktop acceptance.

Synthetic GPL-3.0-or-later fixture: [before.svg](before.svg) → actual saved [after.svg](after.svg).

[![Angle lock](angle-lock.png)](angle-lock.png)

[![Fixed length](length-lock.png)](length-lock.png)

[![Crossing the anchor](crossed-anchor.png)](crossed-anchor.png)

[![Dark narrow angle lock](dark-angle-lock.png)](dark-angle-lock.png)
