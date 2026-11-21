# Rust architecture contract

Status: R1 implements the three pure Rust core/SVG/session libraries under the activated goal. R2 adds the real GTK application boundary; [R2_NATIVE.md](R2_NATIVE.md) records its current behavior and limits. Actual APIs, checks and limits are in [R1_CORE.md](R1_CORE.md); initial dependency evidence is in [R0_FEASIBILITY.md](R0_FEASIBILITY.md).

## Small acyclic workspace

| Crate / boundary | Owns | May depend on |
| --- | --- | --- |
| `bezziator-core` | IDs, coordinate types, editable geometry, topology, selection refs, command inputs, pure algorithms | Small math/utility dependencies; no GTK, XML DOM or renderer |
| `bezziator-svg` | Namespace-aware source tree, SVG semantics, binding typed geometry to XML nodes, preservation, serialization and compatibility reports | `core` |
| `bezziator-session` | Authoritative document aggregate, edit scope/selection, commands, transactions, history, save checkpoints | `core`, `svg` |
| `bezziator-app` | GTK shell, actions, dialogs, pointer/key adapters, viewport, CPU preview and overlays, file-system adapter | `core`, `svg`, `session` |

The dependency direction never reverses. Keep these four boundaries; split a renderer crate only when an actual reuse or build need appears. R0 selects a namespace-resolved XML token/source-range layer and CPU resvg preview; see the feasibility report for pinned dependencies, rejected shortcuts, and probe limits. A preview library's scene is never the document model.

## Reusable editing and host boundary

Keep geometry algorithms, command semantics, and operation inputs/results independent of GTK. The standalone SVG/session combination is the reference host, not an assumption about Inkscape internals. Define narrow interfaces for document/identity bindings, selection and edit scope, coordinate mappings, command invocation, preview, and errors. Specify a session/history adapter contract for atomic changes, exact cancel, one-entry commit, no-op behavior, undo/redo, and dirty checkpoints. A host must supply one authoritative history; an adapter must not add a competing stack.

The R0 host-workflow comparison records required behavior and the limits of source/manual evidence; it selects no integration mechanism. Do not preselect FFI, IPC, a plugin ABI, or a C++ port, or fork the architecture solely for hypothetical adoption. Reuse may be behavior specifications, deterministic fixtures, algorithms, or portable code where practical. Record preconditions, selection/identity remaps, failure guarantees, provenance/licenses, and focused feature adoption notes. The final integration brief identifies portable components, adapter needs, proven coverage/gaps, and open decisions; it does not claim an unchanged Rust/GTK shell can be embedded in Inkscape.

## One document, two synchronized representations

`Session` owns a `DocumentAggregate`: preserved SVG source tree, editable typed geometry bindings, stable internal IDs, revision and compatibility state. The source tree retains original namespaces, attributes and unknown subtrees; the geometry view provides typed operations. Neither is an independently mutable second document.

Every edit transaction stages geometry changes and the corresponding XML patch together, validates them, then commits one new aggregate revision. On any error neither representation changes. Untouched opaque subtrees remain untouched. Serialization consumes the committed aggregate; it must not regenerate a minimal SVG from geometry alone. No GTK callback or renderer cache may write either representation directly.

Keep internal stable IDs separate from author SVG `id` attributes: internal refs survive ordinary edits without renaming linked XML identifiers. Node/segment identity lives in the session and optional versioned metadata, not fabricated public IDs on every control point. Topology commands return explicit ref/identity remaps and compatibility consequences.

## State ownership

Persistent: SVG content and deliberate Bezziator metadata. Transient: selection set, active ref, Object/Edit scope, current tool, viewport, cursor, pivot choice, snapping/proportional settings and live operation. Persisting selected editor preferences later must not accidentally change file dirty state.

`Session` is the sole undo owner. GTK undo stacks, XML-library undo stacks, and render objects do not hold competing histories. A committed edit captures the complete reversible document delta plus command-specific before/after transient state needed to restore coherent selection and edit scope. View navigation and ordinary selection changes stay outside document history. A saved revision checkpoint determines dirty state, including undo back to the saved revision.

## Modal lifecycle

- **Start:** resolve scope and selection; capture starting aggregate, active/selected refs, edit scope, pivot, coordinate mappings and command settings. Provisional extrusion/duplication is part of this transaction.
- **Update:** derive each preview from the captured start plus current input, never by repeatedly transforming the previous preview. Preview and XML changes remain private to the transaction.
- **Confirm:** validate finite geometry, IDs, source bindings, topology and preservation policy; atomically commit changed content once. A semantic no-op creates no undo entry or dirty change.
- **Cancel:** discard preview and restore exact starting content, topology, IDs, selection, active ref and edit scope. Escape, RMB and focus interruption routes use the same cancellation policy.

Changing axis, precision, numeric text, snapping, pivot or proportional radius recomputes from the start. Undo during an active operation cancels its preview first; a subsequent undo affects committed history. Define save/open behavior during an operation explicitly: finish or cancel through the same lifecycle before serialization or replacement.

## Rendering and events

App converts GTK logical coordinates through viewport and SVG transform chains into command coordinates. Hit tests use geometry plus resolved visibility/style and screen-sized pick tolerances. Cached spatial indexes and tessellation are invalidated by revisions, not authoritative.

Render the preserved document with a CPU-capable SVG preview where supported, then draw edit overlays from typed geometry using the same transform chain. Report preview limitations. Picking a hidden/locked/opaque object must not imply it is safely editable. Maintain color/theme-independent selection cues and accessible widget actions.

## IO and long work

File adapters perform local reads and atomic writes; the session chooses what revision to save. Parsing is bounded and disables network entities. Save completion marks only the written revision saved; later edits remain dirty. An error preserves the old file and dirty state. Worker computation uses immutable snapshots and revision tokens; stale results cannot overwrite newer work. GTK objects stay on their owning main context.

Use structured errors with operation/object context. UI errors appear in contextual banners or dialogs and do not reserve permanent blank canvas space. See [SVG_COMPATIBILITY.md](SVG_COMPATIBILITY.md) for preservation and [VALIDATION.md](VALIDATION.md) for failure fixtures.

## Narrow host/session adapter contract

The following responsibilities are interfaces, not permission for a second document or history:

| Host responsibility | Command boundary and guarantee |
| --- | --- |
| Document bindings | Supply immutable revision-tagged geometry, original XML bindings, IDs, resolved locks/visibility/styles, and dependency status. Commit accepts one validated geometry/XML delta only against its captured revision. |
| Selection and edit scope | Supply ordered stable refs and independent active ref; apply the command's explicit remap atomically with its document delta. View-only selection changes do not create document history. |
| Coordinates | Supply typed invertible local/document maps and viewport mapping. Commands reject unresolved/singular inverses before mutation. Renderer coordinates cannot become geometry. |
| Input | Convert focused canvas gestures/numeric input to typed command requests. Text fields own text input and text undo. The same registry serves keyboard, menu, search, and inspector. |
| Preview | Accept immutable speculative snapshots and compatibility reports, tagged by operation/revision. Stale worker output is discarded; it cannot commit itself. |
| History | The standalone session owns one stack. An adopting host supplies its own single transaction owner through begin/update/commit/cancel/undo/redo/checkpoint operations; it must not wrap an independent Bezziator stack. |
| IO/errors | Serialize only committed revisions; return structured operation/object/reason errors and reports. Failure leaves document, source, IDs, dirty state, and history unchanged. |

A modal start captures document revision, refs/scope, coordinates, settings, and provisional identities. Updates replace a private preview derived from that start. Confirm checks expected revision and finite/semantic invariants, then commits one changed aggregate; equality to the captured semantic state commits nothing. Cancel discards the private aggregate and restores the captured transient state exactly. Undo/redo restore document and source together; save marks only the written revision as the checkpoint. Foreign document changes invalidate/cancel the active operation before they can be merged. These requirements are testable without GTK or an Inkscape ABI.
