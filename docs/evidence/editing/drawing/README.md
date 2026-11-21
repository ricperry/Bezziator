# Drawing

Use **Drawing** in the inspector or F3. Add Line, Triangle, Square or Circle at the canvas center; **Primitive size** is in document units, with 0 choosing a visible default. The circle is a four-cubic approximation.

Choose **Pen** for click/drag handles, **Straight** for endpoint clicks, or **Discrete Curves** for endpoint → first control → second control. Exactly one selected open Edit endpoint continues at either end; explicit **Continue Selected Endpoint** explains incompatible selections. Continuation supports line/cubic paths and preserves compound subpaths, transforms and unrelated SVG content.

Click the visible opposite endpoint to close without duplicating its node. Curve closure then asks for two controls. **Enter / Finish** keeps confirmed input and drops hover; **Esc / RMB** restores the capture. Canvas **Ctrl+Z / Ctrl+Shift+Z** undo/redo drawing phases; the finished stroke creates one document history entry. **N** retains confirmed drawing while opening the inspector; Finish/Close returns to canvas. Native fields retain text undo, clipboard and Tab. Real application focus loss cancels drawing, including from command search.

Format, **217 tests**, strict Clippy and build pass. Incremental native checks covered primitives, phases, continuation/closure, cancellation, Save/reopen and exact undo/redo/checkpoints, including two-node closed curves. Light 1440×1000 and dark 18pt 600×800 were inspected in private Sway/software Wayland. These workflows span several builds; they were not all repeated on the final binary. Full-goal/general desktop acceptance remains open. All eight apps exited normally; owned helpers and private sockets were verified stopped/absent.

[Before](before.svg) · [Actual saved drawing](after.svg) · [Saved primitives](primitives.svg). Synthetic fixtures/examples are GPL-3.0-or-later.

[![Saved primitives](primitives.png)](primitives.png)

[![Saved drawing reopened](reopened.png)](reopened.png)

[![Current curve phase](curve-phase.png)](curve-phase.png)

[![Drawing controls](drawing-controls.png)](drawing-controls.png)

