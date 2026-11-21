# Native UI references and proposal

R0 rechecked both source revisions on 2026-10-21; the hashes below still match. These references inform design; they are not copied implementation, a current runtime test, or proof of Bezziator rendering. Recheck source before implementation.

| Sister app | Baseline | Relevant sources |
| --- | --- | --- |
| Toniator | `444bafa65e8fcce23a2182ca750e978c8150918a` | `crates/toniator-app/resources/window.blp`, `toniator.css`; `docs/ui/REFERENCES.md`; `docs/UI_SIMPLIFICATION_PLAN_2026_10_16.md` |
| Chromiator | `06e058bf24e770aa4e91b5c02863b1f9990b86a1` | `resources/window.ui`, `resources/chromiator.css`; `src/session.rs`, `components.rs`, `shell_actions.rs`, `presentation.rs` |

Optional sibling checkouts are `../Toniator` and `../Chromiator`; they are reference material, not build dependencies. Both use pure GTK4, not libadwaita. Toniator uses Blueprint; Chromiator uses GtkBuilder XML. Prefer GtkBuilder XML here to keep build dependencies small. Do not copy mixed gtk-rs generations, their raster/pattern processing, or unverified version pins.

Toniator's existing `docs/examples/showcase/screenshots/editor.png` is a useful visual artifact. Its older `assets/Stage21D_Mockup/MainWindowMockup.png` is superseded. Current source outranks old mockups and stale screenshots. Record separately whether a future reference is source inspection, screenshot inspection, or a live isolated runtime capture.

The native shell is a replaceable host for path/node tools, with enough document handling for safe editing and validation. These sister-app references guide its standalone appearance; they do not imply that Inkscape would adopt the shell.

## Proposed main window

- Native GtkHeaderBar: New/Open/Save and Undo/Redo on the left; title/document/dirty indication centrally; Settings and app menu on the right.
- Canvas dominates the body. A flat right inspector groups Selection, Transform, Handles and relevant tool settings with plain headings and progressive disclosure. Avoid deeply nested cards and persistent debug information.
- A compact footer holds contextual command/numeric feedback, zoom and Fit. Empty notices do not reserve layout space. Errors use dismissible contextual banners; modal dialogs are reserved for decisions that need them.
- Use theme colors, named symbolic icons with accessible names, clear selected/active cues, and focus visibility. Color alone must not encode handle mode or compatibility status.

Toniator's current responsive preference is font-aware: when the canvas and settings no longer fit, Settings replaces the canvas with a pinned Back control and retained settings scroll. Adopt this direction for Bezziator rather than an arbitrary pixel breakpoint. Chromiator's GtkPaned layout with 360px minima is a useful contrasting implementation, not a requirement to impose the same minima here. A normal-width inspector may resize; narrow mode must keep critical controls usable.

## Creative workflow details

Selection summary and active element are clear without covering artwork. Common edits are close to the canvas; advanced geometry settings appear when a tool is invoked. Inspector values use native editable controls with units, sensible precision and one undo transaction per completed edit. Handles have large enough hit areas while markers remain visually precise.

File chooser, clipboard, undo and focus behavior follow GTK. Canvas shortcuts never steal ordinary input from numeric/text fields. Tab remains native focus traversal outside the canvas. Tooltips explain secondary options instead of adding permanent explanatory labels everywhere.

Reference images have explicit placement, opacity, visibility and lock controls. Compatibility information identifies the affected object and reason; an unsupported preview does not masquerade as a missing object.

## Required visual checks

Run the native app under a verified agent-owned session where available and inspect actual output. Cover light/dark themes, large text, normal/narrow sizes, font scaling, empty and complex documents, keyboard-only navigation, long localized labels, Save/error banners and all modal readouts. Capture evidence without controlling the user's personal desktop/browser. If isolation or runtime access is unavailable, report the limit and leave runtime acceptance pending.

## R0 implementation decisions

Use GTK4 `0.11.4` with the `v4_12` API floor, GtkBuilder XML and a Cairo-backed DrawingArea for CPU preview and overlays. This is a selected starting set, not an application runtime result. Dependency versions, licenses, CPU pixel conversion, resource restrictions, and local Fedora evidence are recorded in [R0_FEASIBILITY.md](R0_FEASIBILITY.md).

Attach editing key/gesture controllers to the focusable canvas, scoped to its context. Avoid application-wide unmodified key capture and global document-undo accelerators that also fire within text controls. Modal interruption (focus loss, dialog opening, document replacement) takes the session cancel route before the next command. Inspector spin/text edits stage a session preview and commit once on completion; widget text undo remains local. Test this with an actual GTK window in R2.

A separate headless Sway compositor using pixman, private XDG directories and a private D-Bus session is available for agent-owned runtime checks. Availability alone is not isolation verification or a launched-app result. Record the actual launch/isolation evidence when used. GNOME/Mutter, physical AMD presentation, accessibility tools and human creative-workflow acceptance remain distinct checks.
