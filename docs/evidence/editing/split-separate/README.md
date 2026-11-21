# Split, Rip and Separate

In Edit Mode, select node anchors; their covered handles add no targets.

- **Y — Break / Split Selected Nodes** cuts every selected interior or closed node, preserving every edge and closing seam. Open endpoints stay unchanged. The original boundary ID keeps its incoming side; a fresh copy owns the outgoing side. Closed cuts become open components, with a literal Z edge retained as Line. Cut Automatic modes become Aligned and Symmetrical clears; used controls stay in place.
- **Rip Nodes then Move** uses F3 or the Topology inspector (V remains handles). It stages the same Split and moves only fresh outgoing copies, keeping original sides fixed. Use pointer/numeric components, axes, snap and precision. Enter/LMB confirms, including zero Move; Esc/RMB/focus cancellation restores the capture. Proportional influence and node/handle constraints are unavailable. Moving Q/Arc sides remain guarded; exact Split/Separate retain accepted typed curves without conversion.
- **P — Separate…** opens a Cancel-first menu. **Separate Selected Pieces** transfers selected subpaths, exact edge runs or isolated nodes into a sibling compound object per source. Unselected edges survive using fresh shared-boundary twins. An entirely selected path stays unchanged. Source context, winding/fill-rule and curves are retained, but extracting holes/runs can change filled/overlap appearance. Existing resource/reference/opaque-data guards remain.

Format, **293 tests**, strict Clippy and build pass. Private Sway checks covered light1440×1000 multi-object cuts/Rip and dark18pt600×800 Separate/menu/native text. Split/Separate retained all 14 old edge shapes; Rip kept old nodes fixed. Hidden/focused controls, exact cancel/zero/one-entry undo/redo/checkpoints and actual Rip/Separate Save/reopen were checked. All four apps exited normally; owned helpers and private sockets were verified absent. The full remaining editing matrix stays open.

[Before](before.svg) · [Split snapshot](split.svg) · [Saved Rip](rip.svg) · [Saved Separate](separate.svg). Split is a captured result snapshot; native Save was tested through Rip and Separate. Synthetic examples are GPL-3.0-or-later.

[![Rip preview](rip-preview-normal.png)](rip-preview-normal.png)

[![Narrow Separate menu](separate-menu-narrow.png)](separate-menu-narrow.png)
