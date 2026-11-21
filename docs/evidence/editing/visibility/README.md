# Hide, focus and frame

On the canvas, **H** hides selected elements, **Shift+H** hides unselected elements and **Alt+H** reveals manual hides without reselecting them. Object hides suppress that path’s preview. Edit hides suppress controls, highlights and interaction; base artwork stays visible. A hidden anchor also hides its handles.

**/** or **Numpad Divide** toggles focus isolation separately from manual hides. Exiting focus preserves manual hides; Reveal does not exit focus. Mode changes exit focus while retaining manual hides. New/Open resets editor visibility.

**Numpad Decimal** frames selected geometry and toggles back; **Return View** is also in menu/F3. Ordinary Period remains reserved for pivots. Fit clears the saved return, as do document edits and replacement. A single point centers at current zoom. Native text fields retain typing, undo and Tab.

Format, **198 tests**, strict Clippy and build pass. Brief native checks covered object/control hides, focus/manual-hide separation, patterns excluding hidden anchors without phase shifts, undo/redo preserving hidden selection and source, resized-frame centering/exact return, clean New reset, text focus and cancel-before-hide. No file was written. Normal light 1440×1000, resized 1000×800 and dark 18pt 600×800 used private Sway/software Wayland. Both apps exited normally; all 18 owned processes and private sockets were absent in the launch namespace. This is scoped workflow evidence, not full-goal acceptance.

Synthetic GPL-3.0-or-later [fixture.svg](fixture.svg).

[![Manual hides retained](object-manual-restored.png)](object-manual-restored.png)

[![Edit focus](edit-focus.png)](edit-focus.png)

[![Frame after resize](framed-after-resize.png)](framed-after-resize.png)

[![Dark focus](dark-focus.png)](dark-focus.png)
