# Reference sources and provenance

Research baseline: 2026-10-21. This is a source list for the proposal, not a record of native runtime verification. Pin release-specific behavior during R0; upstream `latest`/`main` may change.

## Blender

- [Bezier control points and handle behavior](https://docs.blender.org/manual/en/latest/modeling/curves_new/editing/control_points.html) and [BezierSplinePoint API](https://docs.blender.org/api/main/bpy.types.BezierSplinePoint.html): per-side handle types; distinguish Auto-to-Aligned and Vector-to-Free manual edits.
- [Curve selection (4.3)](https://docs.blender.org/manual/en/4.3/modeling/curves/selecting.html) and [curve editing (4.3)](https://docs.blender.org/manual/en/4.3/modeling/curves/editing/curve.html): linked/box selection, split/separate/cyclic/dissolve contexts.
- [Numeric transform input (4.2)](https://docs.blender.org/manual/en/4.2/scene_layout/object/editing/transform/control/numeric_input.html) and [precision (4.0)](https://docs.blender.org/manual/en/4.0/scene_layout/object/editing/transform/control/precision.html): numeric/modal and precision conventions.
- [Curve Pen](https://docs.blender.org/manual/en/latest/modeling/curves_new/tools/pen.html): drawing workflow reference, not authority to reuse P against Separate.

Some manual direct fetches were blocked during research; indexed official excerpts/API informed the proposal. No Blender runtime behavior was tested in this preparation. Avoid claiming identical behavior across these mixed manual versions.

## SVG and Inkscape

- [SVG 2 paths](https://www.w3.org/TR/SVG2/paths.html), [coordinates](https://www.w3.org/TR/SVG2/coords.html), and [structure](https://www.w3.org/TR/SVG2/struct.html): path command, coordinate and reference semantics.
- [Inkscape-specific XML attributes](https://wiki.inkscape.org/wiki/Inkscape-specific_XML_attributes) and [DocumentLayers](https://wiki.inkscape.org/wiki/DocumentLayers): namespaces, namedview and layer conventions.
- [Live Path Effects](https://wiki.inkscape.org/wiki/LivePathEffects) and [LPE clone-original source](https://inkscape.gitlab.io/inkscape/doxygen/lpe-clone-original_8cpp_source.html): linked effect/original/rendered geometry.
- [Nodetype issue discussion](https://gitlab.com/inkscape/inkscape/-/issues/1833), [path chemistry source](https://gitlab.com/inkscape/inkscape/-/blob/master/src/path-chemistry.cpp), and [pinned simplify source](https://gitlab.com/inkscape/inkscape/-/blob/6fa4616c2478f4a12a8b5234514b5a848f8ded12/src/path/path-simplify.cpp): indexing and stale/reversed nodetype risks. Issue discussion is supporting context; test release-specific source/fixtures before writing these attributes.

## Native UI and licensing

[gtk-rs GTK4 book](https://gtk-rs.org/gtk4-rs/stable/latest/book/) and [GTK DrawingArea](https://docs.gtk.org/gtk4/class.DrawingArea.html) are primary implementation references. A Cairo-backed DrawingArea is a CPU canvas candidate, not a selected or verified Bezziator renderer.

Sister-app revisions/files and screenshot provenance are listed in [UI_REFERENCE.md](UI_REFERENCE.md); they take precedence over superseded mockups. The rewrite retains this repository's GPL-3.0-or-later license. [Blender licensing](https://www.blender.org/about/license/) and [Inkscape COPYING](https://gitlab.com/inkscape/inkscape/-/raw/master/COPYING) are starting points, not a blanket reuse clearance. Any copied or translated code, fixtures or assets requires exact revision/file license and notice assessment; prefer independently implemented behavior from documented semantics.

Codex official sources are linked in [CODEX.md](CODEX.md).

## R0 pinned source and dependency evidence

The active comparison versions are Blender **5.2.0 LTS `fbe6228777e7`** and Inkscape **1.4.4 `dcaf3e7d9e` (2026-05-05)**, observed with their installed `--version` commands. The previous mixed-version manuals remain supplemental. R0 inspected the following exact sources; source findings do not establish runtime keymap parity or interoperable metadata authoring:

- [Blender pinned curve.cc](https://raw.githubusercontent.com/blender/blender/fbe6228777e7/source/blender/blenkernel/intern/curve.cc): `calchandleNurb_intern`, Auto/Vector/mixed-side construction and partial-selection transitions. GPL-2.0-or-later source was inspected; the project probe is original, without copied implementation. [Probe](evidence/r0/blender_probe.py) and [output](evidence/r0/blender_probe.stdout.txt) record background data-RNA observations.
- [Inkscape 1.4.4 tag](https://gitlab.com/inkscape/inkscape/-/tags/INKSCAPE_1_4_4), [node tool](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/src/ui/tools/node-tool.cpp), [node implementation](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/src/ui/tool/node.cpp), [multi-path manipulator](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/src/ui/tool/multi-path-manipulator.cpp), [node toolbar](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/src/ui/toolbar/node-toolbar.cpp), and [release keymap](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/share/keys/inkscape.xml): host workflow inventory and multi-path/constraint/history comparison.
- [Pinned path manipulator](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/src/ui/tool/path-manipulator.cpp): node-type reader around lines1224–1242 and writer1419–1431 duplicate closed seams; parameter-path handling near1518 differs. These findings require fixture tests before metadata authoring.
- [Pinned LPE item](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/src/object/sp-lpe-item.cpp), [Clone Original](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/src/live_effects/lpe-clone-original.cpp), [Fill Between Many](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/src/live_effects/lpe-fill-between-many.cpp), and [Boolean LPE](https://gitlab.com/inkscape/inkscape/-/raw/INKSCAPE_1_4_4/src/live_effects/lpe-bool.cpp): ancestor recursion, linked-item/path(s), operand groups and linked original/rendered geometry. Known codecs are not claimed exhaustive; unresolved active dependencies remain guarded.
- [roxmltree 0.21.1 manifest](https://docs.rs/crate/roxmltree/0.21.1/source/Cargo.toml.orig), [changelog](https://docs.rs/crate/roxmltree/0.21.1/source/CHANGELOG.md), [attribute ranges](https://docs.rs/roxmltree/0.21.1/roxmltree/struct.Attribute.html), and [parsing options](https://docs.rs/roxmltree/0.21.1/roxmltree/struct.ParsingOptions.html): namespace lookup, source positions, DTD and node-limit policy.
- [svgtypes 0.16.1 path source](https://docs.rs/crate/svgtypes/0.16.1/source/src/path.rs): typed iteration without lexical command spans; implicit moveto becomes lineto. Its exact local manifest and the selected resvg/GTK dependency declarations were inspected; [probe manifest](evidence/r0/probe/Cargo.toml), [lockfile](evidence/r0/probe/Cargo.lock) and [dependency/notice inventory](evidence/r0/probe/dependency-inventory.json) preserve the resolved set.
- [resvg 0.48.1](https://docs.rs/resvg/0.48.1/resvg/) and [usvg image resolver API](https://docs.rs/usvg/0.48.1/usvg/struct.ImageHrefResolver.html): CPU preview candidate. Both string and data callbacks must implement the resource policy. Resvg is a renderer, not an SVG-preservation DOM.

These links support the R0 feasibility decisions. Runtime environment checks, original probe results, selected adaptations, fixture requirements and pending application validation are separated in [R0_FEASIBILITY.md](R0_FEASIBILITY.md).

R1 added [quick-xml0.42.0](https://docs.rs/quick-xml/0.42.0/quick_xml/) as iterative lexical preflight before namespace-aware parsing. The exact cached manifest declares MIT and MSRV1.86; the [root dependency inventory](evidence/r1/dependency-inventory.json) records this set. [R1_CORE.md](R1_CORE.md) records the recursive-parser stack failure, bounded-stack correction and actual depth-boundary test; this dependency is not a second SVG model.
