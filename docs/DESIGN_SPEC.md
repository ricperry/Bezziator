# Native node and handle editor design

Current scope follows the user's 2026-10-23 clarification in [GOAL.md](../GOAL.md): robust node/handle editing with the demonstrated editing capability set and useful native improvements. Booleans are excluded. This overrides older assistant-added wishlist tools and exhaustive host/adoption/validation gates elsewhere in historical contracts; it does not reduce the product to a basic MVP or declare features complete.

## Product and workflow

Bezziator is a standalone Rust GTK4 editor for creative path work using Blender-style selection, transforms and topology in two dimensions. The existing native core and SVG file workflow are its foundation. Success means being able to draw/import/open, select and edit anchors/handles/segments, cancel or undo reliably, and save usable SVG without discarding unrelated content.

The user's 2026-10-30 priority is very rapid, Blender-familiar editing while manually tracing images and working with compound paths. Optimize direct picking, keyboard-driven topology and uninterrupted pointer motion around that creative loop. Retain the existing editing capabilities, preserved SVG appearances and safety guards; do not expand into fill, stroke, gradient or mesh authoring.

The archive is a behavioral reference. Preserve all substantive demonstrated work: primitives and phased curve drawing; independent mixed selection; handle modes, matching and constraints; segment reshape; curve slide/local-normal movement; endpoint/chain-strip/disconnected extrusion; delete/connect/join/merge/break; subdivision; simplify; duplicated inset/outset and optional crossing cleanup; alignment/spacing/random tools; tracing reference; SVG/path-text workflows. Retain native numeric G/R/S, snapping and connected proportional improvements already built. A helper's limited UI reachability is not a reason to discard an expected editing capability.

Recover behavior from [source and tests](../archive/web-prototype/README.prototype.md), not its wishlist. Correct first-selected-only edits, wrong-path copying, destructive import, missing Edit-scope updates, lossy SVG handling, shallow validation and ID issues. Sampled fitting/offset limits must be honest. The required matrix and deliberate boundaries are in GOAL.md.

## Ownership and editing guarantees

Keep the four existing crates and dependency direction. Core geometry and SVG semantics are independent of GTK/rendering; Session owns the source/geometry aggregate, selection transactions and one history. No architecture restart, second document truth or separate undo owner.

Each operation resolves its targets, recomputes previews from captured state, confirms once when changed, and cancels exactly. Preserve stable refs, compound subpaths, seams, fill rules and transforms. Generated/mixed handle modes must remain coherent after edits. Selection and view changes do not dirty the document; native text undo must not trigger document undo.

Use finite coordinates and practical error handling. Exact construction/subdivision needs geometric invariants; approximate slide/reshape/simplify/inset needs declared tolerance, endpoint behavior and representative checks. A universal proof or resource-accounting framework is not a prerequisite for every tool.

## Documents and platform

Retain safe SVG New/Open/Save/Save As, dirty prompts, checkpoints and ordinary failure/conflict behavior. Preserve unrelated namespaces, styles, references and opaque source. Conservative unsupported-content guards remain valid; native Save never silently removes content. General Inkscape replacement, universal host compatibility, ABI/adoption framework, comprehensive Bake/export-loss reporting and a proprietary working format are not completion gates. Legacy .bezvg migration is optional.

Target Fedora/GNOME/Wayland and AMD with native GTK4 and a complete CPU path. Keep the dominant canvas, flat contextual inspector, command search, menus and compact status feedback. Use progressive disclosure, native inputs, sensible focus and accessible selection cues; make normal/narrow and large-text layouts usable.

## Delivery

Deliver missing editing groups on the current stack. Use focused tests and actual app workflows for changed behavior, including cancel/undo and affected Save paths. Reuse unchanged validation; keep concise status and representative screenshots. Existing R0–R6 labels/evidence are history, not a requirement to finish a general-purpose SVG toolchain before node/handle work.

[ROADMAP.md](ROADMAP.md) sets practical priorities. [ARCHITECTURE.md](ARCHITECTURE.md), [GEOMETRY.md](GEOMETRY.md), [INTERACTION_MODEL.md](INTERACTION_MODEL.md), [SHORTCUTS.md](SHORTCUTS.md), [SVG_COMPATIBILITY.md](SVG_COMPATIBILITY.md) and scoped skills supply implementation guidance; the current GOAL controls product scope and verification proportionality when older passages are broader.
