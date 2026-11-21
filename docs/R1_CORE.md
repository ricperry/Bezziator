# R1 pure document, geometry and session core

Implemented 2026-10-21 under the activated [goal](../GOAL.md). At the R1 checkpoint the root workspace contained three substantive libraries. R2 now adds the actual GTK host; see [R2_NATIVE.md](R2_NATIVE.md) for the current superset and limits. The standalone R0 probe is excluded from this workspace. This is a technical core milestone, not a working desktop editor, human acceptance, host parity or native SVG interoperability acceptance.

## Build and evidence

From the root, with the pinned lockfile and a compatible cached Rust toolchain:

```sh
cargo fmt --check
cargo test --offline --workspace
cargo clippy --offline --workspace --all-targets -- -D warnings
cargo build --offline --workspace
```

All pass on Fedora44 with Rust/Cargo1.97.1. The workspace declares MSRV1.92; that older toolchain was not separately tested. Thirty tests cover core4, SVG15 and session11; no GTK app or renderer is part of this check. [Checks](evidence/r1/checks.md), [source/fixture hashes](evidence/r1/checks.sha256), and the [resolved manifest/license inventory](evidence/r1/dependency-inventory.json) make the evidence reviewable. Source and fixtures are original GPL-3.0-or-later work; the inventory is not a legal audit or final distribution notices bundle.

## Implemented boundaries

| Library | Actual responsibilities |
| --- | --- |
| [bezziator-core](../crates/bezziator-core/src/lib.rs) | Finite `f64` constructors and boundary validation; typed Local/Document/Viewport points/vectors/affines; scale-relative inversion/residual checks; checked coordinate round trips and nonzero-displacement representability; stable u128 IDs/allocator and independent side refs; ordered typed compound line/quadratic/cubic/arc/Close geometry. No GTK, XML or history dependency. |
| [bezziator-svg](../crates/bezziator-svg/src/lib.rs) | Original immutable UTF-8 source, owned namespace-resolved element/attribute bindings and full lexical ranges, typed paths and original command/operand spans; local/ancestor/root viewport maps; preserved opaque content and structured object guards; same-topology geometry and whole-path-object affine source patches; one provisional endpoint primitive. Depends on core, not session or GTK. |
| [bezziator-session](../crates/bezziator-session/src/lib.rs) | One authoritative aggregate, transient selection/active/edit scope, captured-start G/R/S, private provisional topology, atomic preview/confirm/cancel, one undo stack and saved checkpoints/tickets. Immutable document snapshots are shared through `Arc`; only the session commits. No GTK or renderer dependency. |

These APIs are a usable narrow host boundary. A future GTK adapter calls selection, begin/update/confirm/cancel and history APIs; it receives immutable source/geometry views. It must not mutate a second document or maintain a second document-undo stack. There is no speculative Inkscape FFI/IPC/plugin binding.

## Coordinate and numerical guarantees

Root SVG user space is Document space. Nested object/group transforms remain in the source and compose into each path's local→document map. The root viewBox/aspect-ratio mapping is separate; SVG2 root `transform` composes **after** the viewBox mapping, outside document user coordinates. Root physical dimensions use CSS96px/in; unresolved percentage/font-relative viewport units, nested SVG viewports, malformed viewBox/aspect-ratio data and unsupported ancestor contexts are guarded.

G accepts document-unit x/y displacement; R accepts signed clockwise degrees about an explicit document pivot; S accepts explicit x/y factors including negative/zero. These are typed command inputs; the numeric text grammar, axes, pivot UI, snapping and proportional editing are later-stage host/tool work. Exact multiples of360 are an identity before trigonometry. Object transforms preserve local path spelling and modify only that path's transform attribute. Partial line/cubic edits map root-space changes back through each object's inverse and preserve its source transform tree.

Nonfinite values, unstable inverses, excessive round-trip cancellation, rounded-away nonzero displacement and overflowing candidate anchors/controls/arc-radius bounds fail before publishing a preview. There is no fixed absolute determinant epsilon. A tiny well-conditioned scale is valid; a huge translation can still make a small requested move unrepresentable and produce a clear error. Floating-point affine operations are subject to the documented checked envelope, not a claim of arbitrary-real exactness.

## Source preservation and patches

Parsing retains the original UTF-8 source (including opaque namespaces, comments, PI, CDATA, defs/styles/metadata and unsupported objects). `roxmltree0.21.1` resolves namespaces; all attribute lookups distinguish no-namespace SVG attributes from foreign/extension attributes. Full parsed attribute ranges and validated quote extraction avoid compact `range_value` limits. Unchanged source is returned exactly; geometry editing never reconstructs a minimal SVG.

`svgtypes0.16.1` validates raw path semantics. The project's own scanner retains ranges for every semantic command and operand, including implicit moveto→lineto operands, relative/smooth forms and adjacent arc flags. Typed subpaths preserve command families, seams and fill rules without normalizing to cubics. The same-topology replacement API rejects identity/layout/type changes without an explicit remap. It simulates each raw command against the output-so-far; only a semantic dependency or changed lexical repeat context causes canonical absolute rewriting. Relative coordinates and S/T reflected controls therefore compensate when required, while later independent commands retain exact bytes. Numeric token boundaries remain valid after replacement.

A patch builds a private candidate from immutable current bindings, rejects overlapping/invalid ranges, reparses, and checks the desired semantic geometry before returning a new aggregate. Stable IDs are reused in the unchanged layout. Failed patches do not alter the original source, geometry, allocator or reports. Entities and XML TAB/LF/CRLF normalization can change decoded offsets; affected partial edits are explicitly blocked until raw↔decoded mapping exists. Whole-object transforms may preserve that `d` untouched.

### Parser/resource defense

A cached compatible dependency was added after a real boundary failure: `quick-xml0.42.0` (MIT, manifest MSRV1.86) provides **iterative lexical preflight only**. It enforces UTF-8 declaration, DTD prohibition and finite depth/node/attribute limits before the semantic parser. It does not replace namespace-aware document truth or supply an independently mutable tree. No script, entity, image or network resolver executes.

The first deep-input test exposed a stack overflow in the recursive semantic parser on Rust's default2MiB test stack. Preflight alone rejected oversize input but accepted depth256 still reproduced the failure. The corrected implementation parses accepted depth>32 synchronously in a scoped, named worker with a bounded16MiB stack, joins it before constructing/returning the aggregate, and reports spawn/panic errors. Normal shallow input needs no worker. A regression proves depth256 parses under the ordinary test harness and depth257 is rejected before recursive parsing. This is not an asynchronous document writer or a competing owner.

Current enforced source limits:32MiB input;250,000 XML nodes; depth256 including empty elements;256 attributes/element;1MiB attribute value;1,000,000 path commands across the document. Command counts are preflighted incrementally before span/typed-geometry allocation, including paths later treated opaque. No allocation, history-memory or interactive-latency performance claim follows from those caps; R6 must measure representative workloads. The eventual renderer/image/reference limits remain R2/R4 work.

## Supported commands and preconditions

| API | Preconditions and behavior |
| --- | --- |
| `set_selection` | Stable existing refs and valid scope objects; active ref remains independent. No history/dirty change. Cannot replace selection during a modal operation. |
| `begin_transform` / `preview_transform` | Nonempty eligible targets. Object refs dominate partial refs on that object. Subpath/segment/anchor targets expand and deduplicate shared anchors; attached cubic controls follow anchors. Explicit selected cubic handles, including collapsed zero-length controls, move independently. Partial refs require membership in Edit scope. Every update derives from the captured seed. |
| `begin_extrude` | Explicit last endpoint of exactly one open line/cubic subpath in scope. Adds a private same-position line endpoint and stable provisional IDs, then uses the same transform engine. No approximate fit. More general E/topology tools remain R4. |
| `confirm` / `cancel` | One changed source/geometry aggregate commits once. Exact identity/no-op leaves source, redo branch, history and dirty state unchanged. Cancel drops private topology/IDs/allocator/selection/active/scope. An invalid update retains the last valid preview but blocks confirmation until a valid update; cancel always remains available. |
| `undo` / `redo` | An active operation is canceled first, without also stepping committed history. Otherwise restore matching source, geometry, IDs and command-specific selection/scope. A changed branch discards only its redo branch. |
| `save_snapshot` / `mark_saved` | Ticket captures a committed revision only; finish/cancel a modal edit first. Host calls completion only after successful write. Session-bound tickets prevent cross-document checkpoint updates; completing an older write leaves later revisions dirty. Actual atomic file IO/conflict handling is R3. |

There is no approximation in the R1 command subset. Imported modes remain unauthored/unknown; the R0 mixed Auto/Vector/Aligned/Symmetrical policy requires later tested commands. Partial quadratic/arc editing and absent/implicit line-handle materialization are explicitly guarded; whole-object affine transforms preserve those path commands. General topology, duplication, SVG clipboard, metadata authoring and advanced tools remain required in later stages.

## Conservative edit guards

Malformed/unsupported path geometry remains opaque and byte-preserved. Inline style properties that could override geometry/coordinates, unresolved stylesheets/animation, clone-instance mappings, definition/conditional/foreign ancestor contexts, locks and effective visibility produce edit-block reasons. Ancestor `display:none` cannot be overridden; inherited visibility and local inline-style precedence are resolved for the supported subset.

Active/direct/original LPE state currently imposes an explicit **document-wide geometry guard** because a complete reverse-dependency graph and every parameter codec have not been proven. This safely covers direct targets, ancestor effects, linked/group/clone inputs, unknown kinds, missing IDs and cycles at the cost of blocking unrelated geometry too. Unused effect definitions alone do not activate this guard. Duplicate SVG IDs, global stylesheet and clone uncertainty are similarly conservative. This is not a claim of complete LPE decoding or broad existing-document editability.

Untouched Inkscape/sodipodi/Bezziator metadata survives. Partial paths carrying node-type or Bezziator metadata are guarded until schema/indexing fixtures prove authoring; whole-object affine edits preserve them. No node-type string or per-side metadata is silently rewritten or invented.

## Evidence boundary and next stage

[Original fixture provenance](../fixtures/r1/README.md) and tests cover every path command family, preserved opaque payloads, namespace aliases/foreign attributes/long equals whitespace; compound holes/seams, nested nonuniform/reflected transforms and root ordering; raw-span dependency closure; finite/conditioning/cancellation extremes; captured-start updates, shared target deduplication, multi-object one-entry commits and late-target atomic failure; provisional topology/ID cancel; no-op/undo/redo/branch/saved-checkpoint correctness; and conservative guards.

R1 does not implement a window, CPU canvas, file dialogs, safe disk Save, external-modification conflicts, numeric-entry UI, handle-mode authoring, full selection tools, approximation algorithms or complete required tool matrix. R2 must add the real native host and inspect rendered output/focus; R3 must prove safe persistence and actual pinned Inkscape round trips. R4/R5/R6 obligations remain unchanged. Pure tests, source review and the R0 image do not substitute for those runtime checks or human acceptance.
