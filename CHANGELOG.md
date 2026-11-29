# Release notes

## 0.1.1 — 2026-11-28

- Edit independent line/cubic nodes and handles on mixed paths while retaining native SVG arcs and Q/T quadratics exactly. Shared native-curve endpoints stay explicitly fixed. Optional arc-to-cubic approximation is labelled shape-changing.
- Show common live SVG text and bounded embedded PNG/JPEG/WebP images. Review supported path-only import subsets while preserving complete source on Open/Save.
- Keep tracing references and stationary artwork visible while current geometry follows movement. Coalesce Move previews without changing final coordinates, cancellation or Undo.
- Keep long XML IDs selectable without widening Settings, and announce node coordinates and handle modes through the bounded keyboard/Orca workflow.
- Handle genuine Flatpak document grants, safe atomic saves and external-file conflicts. Use matching bundled AppImage font configuration and the shared system-theme bridge.
- Keep version and GPL-3.0-or-later information in About, with a native clickable GitHub repository link.

Public evidence uses synthetic fixtures. Reference artwork, raw private-session records and loose local art remain excluded. GTK 4.12 remains the API floor; x86_64 packages target GNOME Platform 50 and host glibc 2.39 or later. No universal SVG/font, cross-distribution or full accessibility certification is implied.
