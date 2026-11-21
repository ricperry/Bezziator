# Interface conventions

Bezziator, Toniator and Chromiator form Creatiator Suite. Each application carries the same checked-in `shared/creatiator` Rust crate and builds independently. Its `gtk` feature owns the shared `creative-suite.css` baseline and read-only system-theme bridge. Bezziator calls the shared implementation directly rather than maintaining separate theme/CSS implementations. Native GTK fonts, colors, focus and high-contrast rules remain authoritative. The bridge follows GNOME color-scheme preferences and Settings-portal preference changes in packages, preserving GTK fallback when unavailable; it never writes desktop settings. Family spacing uses font-relative units; application-specific canvas rendering remains separate.

The app icons share a 128-pixel canvas, dark rounded creative tile and shallow lower edge. Each keeps its existing motif: Toniator's native RGB halftone, Chromiator's colored partitions and Bezziator's Bézier curve with nodes and handles. Bezziator embeds its canonical `assets/appicon.svg` in a GTK resource, so local launches and packages use the same icon without writing an icon cache on startup. Packaging also includes 32/64/128/256/512-pixel PNG derivatives.

The header groups New/Open/Save, Undo/Redo, document title, Settings and Main Menu. Main Menu groups File, Edit, View, application-specific tools and Help. File starts New/Open/Save/Save As; Edit starts Undo/Redo; View starts Settings/Fit/Zoom; Help contains Keyboard Shortcuts/Help/About. Bezziator retains Select, Path and Tools groups for its full command set; F3 searches all commands.

Shared keys are Ctrl+N/O/S/Shift+S, Ctrl+W/Q, Ctrl+, Settings, F1 Help, Ctrl+? Shortcuts, F10 Main Menu, F6 canvas/settings traversal and Ctrl+0/+/− view commands. Bezziator's document undo/redo is canvas-local (Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y); native text fields retain text undo. Unmodified Blender editing keys remain canvas-local. See [shortcuts](SHORTCUTS.md).

Dialogs are transient/modal when making a decision. Destructive decisions default to Cancel; Escape and window close cancel. Informational windows offer Close/Escape, wrapping scrollable text and restore prior focus. Native file choosers retain GTK/portal behavior. Menus and help must retain keyboard access as text scales.

[Accessibility](ACCESSIBILITY.md) records the implementation target and actual gaps. Local private-Sway validation does not certify native GNOME, screen-reader or human workflow acceptance.
