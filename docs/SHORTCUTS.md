# Default shortcut map

Status: current native bindings, with pending bindings explicitly marked. [R2_NATIVE.md](R2_NATIVE.md) records the historical first native slice. Blender is the reference for editing conventions, not a claim of exact equivalence across every Blender version, editor, platform or custom keymap. R0 pins Blender 5.2.0 LTS; source/data-probe evidence is not proof of identical pointer-keymap behavior. All unmodified editing keys require canvas focus; GTK text fields retain ordinary editing and Tab navigation. Caps Lock does not disable I, E or O.

| Context | Key | Action | Relationship |
| --- | --- | --- | --- |
| Canvas | Tab | Object/Edit toggle; multi-object scope | Blender convention |
| Canvas | G / R / S | Move / Rotate / Scale | Blender convention |
| Active modal | Numeric typing | Signed distance / degrees / scale factor | Blender convention; 2D units contract |
| Active modal | X / Y | Axis constraint | Blender convention adapted to 2D |
| Handle-only Move | G / Shift+G | Toggle captured angle / length lock | Signed line / fixed radius; existing numeric input retained |
| Anchor-only Move | G / Shift+G | Toggle Curve Slide / Local Normal | Frozen per-node basis; numeric input retained; mixed refs stay ordinary |
| Active modal | Enter / LMB | Confirm | Blender convention |
| Active modal | Esc / RMB | Cancel exactly | Blender convention |
| Active modal | Ctrl / Shift | Temporary snap / precision | Designed Ctrl toggle and pointer precision; final 15-degree reference policy in GEOMETRY |
| Active modal | Wheel | Proportional influence radius | Blender convention |
| Canvas | A / Alt+A | Select all / deselect all | Blender convention |
| Canvas | B | Mixed control/crossing-segment box select | Incident segments are omitted when their own controls are boxed |
| Edit canvas | LMB / Shift+LMB | Direct node/handle/segment pick / mixed add-toggle | No type gate; plain re-click retains drag target |
| Edit canvas | Alt+LMB / Alt+Shift+LMB | Cycle coincident refs/subpath / cycle and add-toggle | Explicit cycling keeps ordinary clicks and drags predictable |
| Edit | L / Shift+L | Select / deselect same-kind refs in pointed subpath | Canvas only; never Simplify |
| Edit, anchor | Ctrl+LMB | Add shortest anchor route / start new chain | Fewest edges; forward source-order tie; no drag |
| Canvas | N | Inspector toggle | Blender sidebar convention; never hints overlay |
| Canvas | H / Shift+H / Alt+H | Hide selected / unselected / Reveal manual hides | Transient; focus stays separate |
| Canvas | / or Numpad Divide | Toggle focus selection | Manual hides retained on exit |
| Canvas, no modal | Numpad Decimal | Frame selection / return view | Main Period opens Pivot; modal decimal stays numeric |
| Canvas | F3 | Command search | Blender convention |
| Edit | V | Handle-mode menu | Blender curve convention |
| Edit/Select, segment | LMB drag | Fixed-endpoint reshape at captured interior point | Release confirms; G retains endpoint Move |
| Canvas | Shift+D | Duplicate then Move | Blender convention |
| Idle canvas | E | Extrude Selection then Move | Whole paths/runs form strips; uncovered endpoints extend; isolated nodes/handle owners grow line tips |
| Idle canvas | I | Duplicate Inset / Outset | Starts at 0u; signed horizontal pointer distance or typed units; source retained |
| Edit | F | Connect suitable endpoints / close | Blender make-segment convention |
| Edit | M | Merge menu | Blender convention adapted to SVG topology |
| Idle Edit canvas | Y | Break / Split Selected Nodes | All selected nodes; edges retained, endpoints no-op |
| Idle Edit canvas | P | Separate menu (Cancel first) | Selected pieces become sibling objects; native fields own P |
| Idle canvas, current mode | X / Delete | Delete menu (Cancel first) | X remains modal axis; native fields own Delete/Backspace/Ctrl+X |
| Edit, pending | Ctrl+X | Dissolve (use named action currently) | Native text Cut retained; no binding shipped |
| Edit, pending | Alt+C | Toggle cyclic (not implemented) | Distinct from geometry-preserving Open at Seam; no alias shipped |
| Canvas; eligible G/R/S | O / Alt+O | Proportional editing / connected-only toggle | Recomputes captured preview and retains numeric input |
| Idle canvas | Shift+S | 2D cursor menu | Cancel first; pointer, origin, active or document center |
| Idle canvas | Period | Pivot menu | Six inspector pivots; modal Period stays numeric |
| Application | Ctrl+N / Ctrl+O | New / Open | Native GTK convention |
| Application | Ctrl+S / Ctrl+Shift+S | Native SVG Save / Save As | Native GTK convention |
| Canvas / suitable nontext focus | Ctrl+Z / Ctrl+Shift+Z | Session Undo / Redo | GTK/Blender-compatible convention |
| Text/numeric field focus | Ctrl+C / X / V, Tab, Ctrl+Z / Ctrl+Shift+Z | Native widget clipboard, focus and text undo/redo | Widget takes precedence; no simultaneous session undo |
| Canvas, pending | Ctrl+C / Ctrl+V | Geometry Copy / Paste | No geometry binding shipped; use named path-text copy commands |
| Drawing, canvas | Enter / Esc or RMB | Finish confirmed input / cancel stroke | Hover is discarded; curve controls are confirmed individually |
| Drawing, canvas | Ctrl+Z / Ctrl+Shift+Z | Undo / Redo drawing phase | Final stroke is one document entry; native text undo unchanged |

Invert Selection, Select Same Kind as Active, Select Shortest Route, all Incoming/Outgoing handles and configured Odd/Even/Every Nth patterns have shared menu/F3/inspector paths. Hide/reveal/focus/frame are transient shared menu/F3 actions as above; they do not write SVG visibility. Reshape Selected Segments is a menu/F3/inspector action using selected segment midpoints. Cut is a menu/search action initially because Ctrl+X retains Dissolve in Edit Mode. Subdivide, Simplify, Offset/Inset, Reverse, Pen and chain-strip extrusion are initially search/menu actions. Current tool scope is defined in [GOAL.md](../GOAL.md). Assign additional shortcuts only after checking Blender meanings, native conflicts and tool context. The prototype's Ctrl+R subdivision, B break, L simplify, N hints and P Segment bindings are historical and must not leak into defaults.

G/Shift+G during eligible handle-only Move toggle angle/length constraints. Anchor-only Move uses G/Shift+G for Curve Slide/Local Normal. Period exposes Median, Bounds, Active, Individual, Document Center and 2D Cursor pivots. O/Alt+O work during ordinary Move/Rotate/Scale; reshape, offset, constrained node/handle motion, construction Move and reference adjustment keep their separate behavior. Pivot/cursor choices and influence toggles share menu/F3 commands and stay synchronized with the inspector. Transform orientation cycling and shortcut customization remain later work.

Drawing method, Continue Selected Endpoint, Add Line/Triangle/Square/Circle, Finish and Close are shared inspector/menu/F3 actions. Pen supports click/drag; Discrete Curve uses endpoint/first-control/second-control clicks. Primitive size is configured in the Drawing inspector; no extra drawing shortcut takes P.

Duplicate then Move (Shift+D) and Extrude Selection then Move (E) share canvas/menu/F3/Topology inspector routes. Idle E excludes Ctrl/Alt/Super/Meta/Shift; during Move, e remains numeric exponent input. E processes every selected owner/component together: Object/Subpath ownership dominates, selected edges and adjacent selected nodes form runs, actual handles target their owning nodes, uncovered open endpoints extend, and other isolated nodes grow line tips. Full closed paths retain fixed and opposite moving contours. Object-mode E needs no manual mode toggle; it temporarily displays moving controls, then confirms back to Object Mode with generated paths selected, or cancels exactly. Extrude Open Endpoints / Extrude Selected Chains / Extrude Nodes as Lines remain explicit menu/F3/inspector alternatives. Contextual/chain/line construction Move keeps bases fixed and rejects G/Shift+G constraints and proportional influence while retaining numeric/axes/snap/precision input.

Delete Selection / Owning Paths / Nodes (Refit) / Segments, Collapse Handles, Open at Seam, Close Subpaths and Reverse Subpaths share menu/F3/Topology inspector routes. Node-delete tolerance is configured before the instant edit; failure/no-op/cancel does not add history. Open at Seam retains all edges; Delete Segments explicitly removes edges.

Idle canvas F connects/joins exactly two open endpoint nodes; M opens the Cancel-first Merge menu. Mean merge and Dissolve Selected Nodes (Refit) also use shared menu/F3/Topology inspector actions. Mean handles all eligible subpath groups, not only the first.

Rip Nodes then Move is a named menu/F3/Topology inspector action without a new shortcut; V remains the handle menu. It stages Split in the existing Move owner, with exact cancel/one undo and fixed original sides.

Live Subdivide/Simplify are shared menu/F3/inspector actions, with no new global shortcut. Configure or change count/tolerance in native inspector fields during preview; N/Back preserves the operation. Canvas Enter/LMB applies, Esc/RMB cancels. Field Enter, text undo and Tab stay native.

**I** starts Duplicate Inset / Outset at **0u** on an idle focused canvas; the shared menu/F3/inspector route remains available. Each fresh invocation resets to zero after earlier pointer/numeric edits or Apply/Cancel. Move horizontally in document units to change signed distance, or type a distance with optional units (for example `-2mm`); Backspace clears numeric input back to pointer motion. Shift gives pointer precision. Positive closed distance expands material; positive open distance moves to the directed right. This is the SVG offset tool, not Blender mesh-face inset. Its distance, tolerance and **Dissolve crossings** option remain live native controls; N/Back and field focus preserve the preview, then canvas motion rebases at the configured distance. Hovering the canvas while a field owns focus does not edit. Field text/Enter/Tab stays native. Canvas Enter/LMB or Apply confirms once; Esc/RMB cancels, including provisional copies. Fresh S starts at factor 1 and E at zero displacement at the current invocation pointer; a stationary pointer remains neutral with snapping enabled. Continuous pointer capture uses the existing Wayland path, with the same bounded fallback when capture is unavailable. Offset fitting first attempts each complete source curve with its endpoint tangents; an inflection alone does not require a new node. Tolerance remains document-space. With Dissolve crossings off, full raw loops/reversed branches and generated contour collisions remain. Enabling it resolves intersections into Free corner nodes, keeps every valid island/hole and removes inverted branches; unresolved touches/collapse remain guarded in dissolved mode.

## Shared application shell

Application-wide native actions: Ctrl+W/Ctrl+Q close through the existing dirty-save workflow; Ctrl+, opens Settings; Ctrl+0 fits; Ctrl++/Ctrl+− zooms; F1 opens local Help; Ctrl+? opens Keyboard Shortcuts. F10 opens Main Menu; F6 switches canvas/Settings regions. Ctrl+Y is a canvas-only Redo alias. Native text fields retain their own clipboard, undo/redo and Tab behavior. Existing unmodified Blender canvas bindings remain unchanged.

Keyboard selection and readback: on the focused canvas, Page Down / Page Up selects the next/previous visible unlocked path in Object Mode, or node within current Edit scope. F4 reads active coordinates and handle modes. G → numeric X → Tab → numeric Y → Enter moves and confirms. On GTK 4.12 the F4 fallback focuses the selectable native summary; F6 returns to the canvas. Full source XML IDs remain selectable in their own read-only field.
