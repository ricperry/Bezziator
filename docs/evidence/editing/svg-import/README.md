# Add SVG paths to the current document

Use **Import SVG Paths…** from the menu, F3 or inspector. The chooser preserves the current document, tracing reference and binding. Successful import selects all added objects, joins Edit scope/focus and returns to Select/canvas. Cancel or rejected input preserves committed source, selection and history. Import commits one undo entry.

Accepted path/group/gradient content stays together: compound holes, raw commands, transforms, supported presentation and gradient references survive. Fresh public/private IDs isolate repeated imports; known native modes are rekeyed. Placement centers the incoming viewport at the document center while preserving CSS-pixel size, independently of GTK zoom and target viewBox scale.

This is a bounded path import. CSS stylesheets, effects/clones, external resources, text/images, opaque or stale private metadata, unresolved references and crop-dependent content reject with a reason. Relative presentation lengths and ambiguous user-space gradient coordinates remain guarded. See [the supported subset](../../../SVG_COMPATIBILITY.md#supported-path-import).

Format, **371 tests**, strict Clippy and build pass. Incremental private Sway checks: light1440×1000 f2a passed additive/repeated import, gradient/default/hole appearance, scope/history, Save and atomic CSS/crop rejection. Final e147 dark18pt600×800 passed inspector Import during a Pen draft, discarded the draft, returned Select/canvas and retained all seven existing paths. Imported authored IDs were freshly rekeyed with modes preserved; Move/undo/redo passed. Actual Save and cross-folder Save As were exact; cold reopen retained source/public IDs, all eight paths' geometry/modes, authoritative private IDs and tracing payload/pose, clean with no history. Final e147 fixes generated-property relocation; prior normal checks were not all rerun. Owned apps exited normally; all19 known PIDs were absent. Three inactive sockets remain ignored, with no deletion. No universal SVG/platform or human acceptance is claimed.

[Before import](before.svg) · [Incoming SVG](incoming.svg) · [Actual saved result](after.svg). Synthetic fixtures are GPL-3.0-or-later; the final result also includes repeated and authored input.

[![Imported compound and gradient paths](imported-normal.png)](imported-normal.png)

[![Narrow authored import result](imported-narrow-final.png)](imported-narrow-final.png)
