# Bezziator

A native Rust/GTK4 path and node editor with Blender-style canvas interaction and source-preserving SVG documents. Edit anchors, handles, segments, subpaths and objects; draw paths, refine curves, change topology, create offsets and trace images. Bezziator focuses on paths and nodes. The archived web prototype remains available as historical reference.

Part of [**Creatiator Suite**](https://ricperry.github.io/CreatiatorSuite/), alongside [Toniator](https://github.com/ricperry/Toniator) for halftones and [Chromiator](https://github.com/ricperry/Chromiator) for color mapping. The applications share native presentation code and an icon family while keeping their own creative workflows and documents.

## Get the app

Download the x86_64 AppImage or Flatpak from [GitHub Releases](https://github.com/ricperry/Bezziator/releases/tag/v0.1.1), then follow [Installing](docs/INSTALLING.md). The current version is **0.1.1**; [release notes](CHANGELOG.md) describe the changes. Native source and independent package builds are covered by [Building](docs/BUILDING.md).

## First steps

```sh
cargo run --locked --offline -p bezziator-app -- fixtures/r2/edit-workflow.svg
```

Select a path and press Tab to edit. G/R/S move, rotate and scale; type values, Enter confirms and Escape cancels. Curve/Pen draws paths. V opens handle modes; F3 searches commands. Settings contains the contextual editing controls. [The user guide](docs/USING_BEZZIATOR.md) explains the workflow.

## Creative workflows

Mix nodes, handles and segments directly with Shift selection; Alt cycles overlaps. Use Path for topology, handles, subdivision, simplify and duplicated inset/outset. Add supported SVG paths to the current document with File → Import SVG Paths. Load a separate tracing image with its own pose, opacity, visibility and lock controls.

Native SVG Save preserves unsupported content, namespaces and unrelated source. Unsupported content can remain uneditable or have limited preview; [SVG compatibility](docs/SVG_COMPATIBILITY.md) describes the boundaries. [Review guides](docs/evidence/editing/README.md) record scoped native checks; the [public evidence policy](docs/evidence/README.md) distinguishes published reports from local raw sessions.

## Keyboard and accessibility

Ctrl+N/O/S/Shift+S handles documents, Ctrl+W/Q closes through the safe dirty workflow. F10 opens Main Menu, F1 Help, Ctrl+? Keyboard Shortcuts, Ctrl+, Settings and F6 switches canvas/settings. Ctrl+0 fits and Ctrl++/− zooms. Canvas Ctrl+Z/Shift+Z/Y controls document history; native fields retain text undo and Tab traversal. [Shortcuts](docs/SHORTCUTS.md), [interface conventions](docs/INTERFACE_CONVENTIONS.md) and [accessibility](docs/ACCESSIBILITY.md) record shared behavior and known gaps.

## Documentation

- [User guide](docs/USING_BEZZIATOR.md), [Installing](docs/INSTALLING.md) and [Building](docs/BUILDING.md).
- [Authoritative goal](GOAL.md), [progress tracker](ProgressTracker.md), [design](docs/DESIGN_SPEC.md) and [roadmap](docs/ROADMAP.md).
- [Architecture](docs/ARCHITECTURE.md), [interaction](docs/INTERACTION_MODEL.md) and [SVG compatibility](docs/SVG_COMPATIBILITY.md).
- [Native evidence index](docs/evidence/editing/README.md), [R1 core](docs/R1_CORE.md), [R2 native](docs/R2_NATIVE.md) and [R3 files](docs/R3_FILES.md).
- [Archived web prototype](archive/web-prototype/README.md).

## Development

The Rust workspace separates geometry, SVG preservation, Session history and the GTK adapter. The checked-in [creatiator crate](shared/creatiator/README.md) supplies the common stylesheet and system-theme bridge. Use the format/test/Clippy/build commands in [Building](docs/BUILDING.md). Builds are independent of sibling checkouts and registry publication. Fedora/GNOME/Wayland and AMD systems are targets, with a complete CPU path.

The local goal capability set and representative native workflows are documented in [the matrix assessment](ProgressTracker.md#required-matrix-assessment--local-capability-set-delivered). The stabilization source passes 449 workspace tests. Scoped private GNOME, package, Orca and exact SVG checks are recorded in [the qualification report](docs/evidence/editing/stabilization-20261128/qualification.md) and [native-curve proof](docs/evidence/editing/stabilization-20261128/exact-native-arcs.md); these do not imply exhaustive platform or accessibility acceptance. The artist confirmed precise placement on the earlier named tracing build, as attributed in those reports. User artwork remains preserved locally; the complete archived implementation is included in the source tree.

## License and credits

Copyright © 2026 Richard Perry. GNU GPL version 3 or later; see [LICENSE](LICENSE). Built with Rust, GTK4, Cairo and resvg. The editable application icon is [assets/appicon.svg](assets/appicon.svg): the existing Bézier curve, nodes and handles on the common Creatiator tile. The same embedded SVG serves native launches and packages; PNG derivatives support packaged icon sizes. Bundled dependency notices and provenance accompany local packages.
