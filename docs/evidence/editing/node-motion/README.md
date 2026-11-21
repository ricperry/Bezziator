# Curve Slide and Local-Normal Move

In Edit Mode, select only anchors and press **G** to Move. Press **G** again for Curve Slide; **Shift+G** selects Local Normal. Repeating the chosen mode returns to Free. F3 offers **Slide Nodes Along Curve** and **Move Nodes Along Local Normal**.

Numeric Move vectors/X/Y apply before projection; use **Y10** for a horizontal curve’s normal. Enter confirms one undoable edit; Esc cancels exactly. Configure Slide tolerance before invocation (default **.01u**).

Slide follows each adjacent source curve, clamps at its neighbor, extends an open endpoint’s tangent and wraps closed cubic seams. Composite spans use a sampled fit, not a certified whole-curve bound. Corners/extensions may need less motion or looser tolerance; very tight tolerances can safely reach the calculation cap. Q/Arc/literal-Close spans are not implicitly converted. Native handle modes remain active; incompatible constraints reject the preview.

Format, **175 tests**, strict Clippy and build pass. Incremental private Sway/software-Wayland checks covered normal projection, curved slide/distance, toggles, numeric input, exact cancel, Save/undo/redo and the final Settings-to-canvas pointer rebase. Normal light 1440×1000 and dark 18pt 600×800 were inspected. A .0001 tolerance reached the work cap safely. All four apps exited normally; the launch-namespace check found all 14 owned PIDs and private sockets absent. This is scoped evidence, not full-goal acceptance.

Synthetic GPL-3.0-or-later fixture: [before.svg](before.svg) → actual saved [after.svg](after.svg).

[![Local normal](normal-move.png)](normal-move.png)

[![Curve slide](curve-slide.png)](curve-slide.png)

[![Narrow normal](narrow-normal.png)](narrow-normal.png)

[![Narrow node settings](narrow-settings.png)](narrow-settings.png)
