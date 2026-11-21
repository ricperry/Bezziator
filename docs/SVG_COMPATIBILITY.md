# SVG and Inkscape compatibility contract

Status: active native persistence contract. [R0_FEASIBILITY.md](R0_FEASIBILITY.md) pins parser/preview candidates, source evidence, metadata schema and fixture requirements; no application round-trip claim has been demonstrated.

## Primary format and preservation

Native `.svg` is the working format. Open and Save retain a namespace-aware original XML tree with typed bindings for supported editable geometry. Do not parse SVG by regular expression or recreate the file from only visible paths. Preserve unknown elements/attributes, namespace bindings, document order, comments and processing instructions, and unrelated content. Exact whole-file byte identity is not promised after an edit; unchanged opaque payloads and semantic identity are preservation requirements.

Retain `defs`, IDs and references, styles/CSS, groups and transforms, layers, `viewBox`, dimensions/units, `preserveAspectRatio`, metadata, `sodipodi:namedview`, `inkscape:*`, `sodipodi:*`, and unfamiliar namespaces. Prefix spelling may change only without changing namespace semantics or embedded reference meaning. Do not silently flatten inherited style, CSS selectors, linked paint servers, `<use>`/clones, clipping/masks, filters, text or external-resource references.

Disable external entity/network fetching; do not execute scripts. Apply bounded parser/resource limits. Preserving a reference does not authorize fetching it. Preview may use local resources only under an explicit resource policy; missing or blocked resources produce a report and remain preserved.

Enable editing only when effective geometry/coordinates and required visibility, locks, fill and style semantics are resolved. CSS `d`/`transform`, animation, unresolved inherited style/viewport rules or unsupported clone-instance mappings can override XML path attributes; preserve and report/block affected operations until their bindings are proven. The preview scene cannot silently substitute for typed source bindings.

Preservation enables focused path editing inside existing documents. It does not require implementing text, raster, layout, filter, gradient, or general style authoring.

## Separate capability dimensions

Per-object reports use these outcomes, with reasons and affected IDs: `edited`, `preserved-opaque`, `preview-limited`, `converted`, `dropped`, `blocked`. Preview limitation can accompany preservation or editing; it is not a synonym for data loss. Native Save must never quietly produce `dropped`. Explicit destructive/export conversion lists the loss before writing the derived output.

| Content | Native behavior direction |
| --- | --- |
| Supported path geometry | Editable while preserving unrelated attributes, style and references. |
| Quadratic and arc commands | Preserve original semantics until explicit conversion; cubic-only tools can block with a Convert action. |
| Groups, units and nested transforms | Preserve coordinate hierarchy; map commands through transforms. |
| Compound paths and holes | Keep subpaths in one object, fill rule and winding; test both fill rules. |
| CSS, `<use>`/clones and inherited styles | Preserve and render when supported; edit only with defined reference/style semantics. |
| Text, gradients, filters, masks, clipping and foreign nodes | Preserve even without editing or accurate preview; report limits. |
| Inkscape layers, namedview, metadata and namespaces | Preserve on Save; author only deliberately supported fields. |
| Inkscape Live Path Effects | Preserve as an opaque linked feature until explicit supported conversion. |

## Inkscape path metadata

`inkscape:original-d`, `inkscape:path-effect`, referenced effect definitions and rendered `d` form a linked LPE state. Never edit only `d` and leave stale original/effect links. Before enabling an edit, detect LPE on the target, effective ancestor/group effects, and known references that make the target an input to an LPE elsewhere. Block edits that could stale any linked effect output unless a supported atomic dependency update or explicit Bake/Convert resolves the affected feature. Incomplete dependency resolution is a reason to treat the affected edit conservatively, not permission to edit only the apparent plain path. Offer explicit Bake/Convert to normal editable geometry with consequences for effect editability and references. Specify whether conversion replaces or creates an object, preserve/remap IDs deliberately, and validate all references transactionally.

`sodipodi:nodetypes` uses node-level codes associated with path data; known codes include corner (`c`), smooth (`s`), symmetric (`z`) and automatic (`a`). It cannot encode all independent Blender per-side modes. Before writing it, pin an Inkscape release and fixtures for command/node indexing, closed seams, compound subpaths, reverse and topology changes. Never merely copy a stale string after editing or assume every command is one node.

Preserve existing nodetypes untouched when geometry is untouched. Supported edits update/invalidate them according to tested semantics and an explicit report. Persist extra Bezziator per-side modes only in a versioned namespaced extension whose namespace/schema and fallback are defined in the R0 report. Ordinary SVG coordinates remain usable without that extension. Do not overload `sodipodi` attributes with new meanings.

## Conversion and export

Native Save preserves unsupported content. **Export Plain SVG** writes a distinct output with a per-object compatibility/loss report; it does not overwrite the native document or mark it saved. A plain export may preserve standard unsupported SVG features while removing editor metadata; a “paths only” export is a different explicitly lossy option, not a disguised plain export.

Conversions specify exact versus approximate geometry. Quadratic-to-cubic is exact; arc-to-cubic, effects baking through tessellation, offsets and refitting require explicit tolerances and output verification. Ordinary Open/Save does not normalize all paths into M/L/C/Z. Avoid unnecessary numeric rounding; output precision must satisfy geometry tolerances and round-trip tests.

The archived `.bezvg` format may receive a one-time optional importer after the native workflow exists. It is not the default format, ongoing source of document truth, or a compatibility obligation for every future version.

## Safe file lifecycle

Save/Save As serialize a validated committed revision, write a temporary file in the destination directory, flush/check errors as supported, and atomically replace only after success. Preserve the previous file on failure; handle permissions, disk-full, cancellation and external modification conflicts without falsely clearing dirty state. Resolve symlink and overwrite behavior explicitly with native file dialogs.

New/Open/Close with unsaved work offers Save, Discard or Cancel. Save failure keeps the old document active and dirty. Save As updates location/checkpoint only after success. Never silently drop incompatible content to make a Save succeed. Undo/redo must restore both geometry and corresponding source metadata.

See [REFERENCES.md](REFERENCES.md) for SVG and Inkscape sources, and [VALIDATION.md](VALIDATION.md) for the required fixture matrix.

## Owned tracing reference

The current tracing tool authors one direct-root SVG `image` with `urn:bezziator:document:1` `reference` state (version1), embedded canonical RGB/RGBA8 PNG, centered bounds and a finite translate/rotate/positive-uniform-scale pose. Opacity, visibility and lock are persisted with matching SVG attributes. JSON float-roundtrip parsing preserves authored binary64 pose values exactly for the strict matrix/state agreement check. New images fit80% of the root page, behind the first root child containing paths and above earlier page backgrounds; with no paths they append above existing content. Arbitrary group/style stacking is preserved, not rearranged.

PNG/JPEG/WebP input is decoded locally by the pinned cached image codecs and converted to PNG. Limits are16MiB input,16MP/16384px per side,128MiB decoder allocation and8MiB encoded PNG; native source/parser budgets remain. The narrow large-attribute exception applies only to a fully validated owned PNG href. Ambiguous/invalid owned state is preserved and reference edits reject. Pose-only reparsing reuses an immutable previously validated payload only when encoded bytes/dimensions match; fresh Open validates it again.

Unmanaged images remain exact native source and are not adopted or loaded. Disposable preview blanks their image/nonfragment-filter-image hrefs; file/network resolution remains denied and only the validated owned PNG is admitted. Save As recognizes only that known base-independent private schema. Missing/blocked resources retain compatibility notices; no standalone asset manager or universal image/host claim is made. [Affected tracing checks](evidence/editing/tracing-reference/README.md) include native Save/Save As and cold reopen with exact payload/pose/properties and path modes; private Sway scope and narrow chooser limits remain explicit.

## Supported path import

Import composes all accepted root content inside namespace-preserving groups, retaining raw path commands, compound holes, local transforms, supported presentation/inline declarations, gradient definitions/chains, titles/descriptions and comments. Public IDs and parsed internal href/paint/ARIA references are remapped together. Known authoritative native path IDs/modes are rekeyed; stale/malformed/unknown private attributes reject even on hidden/definition paths. Q/T/Arc commands stay unconverted. Destination source, tracing image, existing IDs/geometry and file binding remain intact.

Default placement centers incoming viewport content at the current document center, preserving one source CSS/SVG pixel per destination CSS/SVG pixel through the destination viewport inverse, independent of GTK zoom. Root viewBox/PAR/transform are composed explicitly. A defaults group isolates destination presentation, including marker/render/color defaults, before source root presentation overrides. Imported paths are checked for source/geometry agreement and safe Object editing.

The bounded subset accepts paths/groups/defs/linear or radial gradients/stops/title/desc, including supported inline presentation. CSS stylesheets, scripts, animation, use/clones, images/text/foreign payloads, nested viewports, effects, external/base-dependent resources, unknown attributes/IDREF grammar and opaque metadata reject with a reason. User-space gradients need resolved explicit numeric/absolute coordinates; relative presentation/dash lengths and ambiguous percentage viewport dependencies are guarded. Gradient chains are bounded. Crop-dependent artwork is rejected using conservative painted bounds before and after the source root transform; explicit visible overflow is preserved without cropping. This is a supported path workflow, not a general asset merge or SVG compatibility certificate. Accepted fixture pixels and focused pure invariants pass; [affected private Sway native checks](evidence/editing/svg-import/README.md) include repeated/authored import, Save As and exact cold reopen. This does not establish general SVG import fidelity.
