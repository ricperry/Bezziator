# Accessibility

The target is native GTK4 `GtkAccessible` and AT-SPI2 semantics, with WCAG 2.2 AA principles interpreted for desktop software through WCAG2ICT. This is an implementation target, not a conformance or screen-reader certification.

References: [GTK accessibility](https://docs.gtk.org/gtk4/section-accessibility.html), [WCAG 2.2](https://www.w3.org/TR/WCAG22/) and [WCAG2ICT](https://www.w3.org/TR/wcag2ict-22/).

Native controls retain theme fonts, contrast and focus indication. Header icon buttons have tooltips; Main Menu and the canvas have accessible names. Controls use native keyboard traversal, text editing and clipboard behavior. Help and shortcut windows wrap/scroll and can close with Escape; destructive decisions retain default Cancel and native file choosers.

F10 opens Main Menu, F1 opens Help, Ctrl+? shows shortcuts, Ctrl+, opens Settings and F6 changes the canvas/settings region. Narrow layouts show a Back control for the canvas. Canvas keys are context-local so ordinary typing and text undo remain native.

The canvas supports source-order keyboard selection: Page Down / Page Up selects a single visible unlocked path in Object Mode, or a node within Edit scope. The selection readout exposes document-space coordinates and handle modes. G → X displacement → Tab → Y displacement → Enter commits once; Escape cancels. F4 explicitly repeats the readout. GTK 4.14+ announcements use an optional runtime API; the application retains its GTK 4.12 ABI, where F4 focuses the selectable native readout and F6 returns to the canvas. The canvas description stays static to avoid duplicate speech from description changes. Full XML IDs remain selectable in a read-only native field without increasing inspector width.

The basic select-node → announce coordinates/modes → numeric move → confirm/readback loop passed in an actual private Orca session with silent Speech Dispatcher, alongside source/history assertions. This verifies generated Orca speech text, not physical audio or human usability. Long-ID readback and dark 18pt 650×900 Settings were checked through AT-SPI and actual rendered captures. See [stabilization evidence](evidence/editing/stabilization-20261128/README.md).

Known gaps: the canvas does not expose individual spatial nodes/handles as accessible child widgets, and general handle browsing and all editing combinations have not received full screen-reader validation. Some complex SVG preview limitations require textual compatibility reports. GNOME/Mutter, physical AMD presentation, 2× scaling, physical audio and human accessibility acceptance remain open. Private Sway captures and bounded Orca/AT-SPI readback cover only the recorded environment and controls.
