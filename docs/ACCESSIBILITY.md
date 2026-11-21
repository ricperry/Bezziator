# Accessibility

The target is native GTK4 `GtkAccessible` and AT-SPI2 semantics, with WCAG 2.2 AA principles interpreted for desktop software through WCAG2ICT. This is an implementation target, not a conformance or screen-reader certification.

References: [GTK accessibility](https://docs.gtk.org/gtk4/section-accessibility.html), [WCAG 2.2](https://www.w3.org/TR/WCAG22/) and [WCAG2ICT](https://www.w3.org/TR/wcag2ict-22/).

Native controls retain theme fonts, contrast and focus indication. Header icon buttons have tooltips; Main Menu and the canvas have accessible names. Controls use native keyboard traversal, text editing and clipboard behavior. Help and shortcut windows wrap/scroll and can close with Escape; destructive decisions retain default Cancel and native file choosers.

F10 opens Main Menu, F1 opens Help, Ctrl+? shows shortcuts, Ctrl+, opens Settings and F6 changes the canvas/settings region. Narrow layouts show a Back control for the canvas. Canvas keys are context-local so ordinary typing and text undo remain native.

Known gaps: the drawing canvas exposes an accessible name and command description, but spatial nodes/handles and selection geometry do not yet expose a complete screen-reader interaction model. Some complex SVG preview limitations require textual compatibility reports. Full Orca validation, GNOME/Mutter, physical AMD presentation, 2× scaling and human accessibility acceptance remain open. Private Sway screenshots and bounded AT-SPI readback cover only the recorded environment and controls.
