# Selection tools and patterns

Use **Selection tools…** or F3 for Invert, Same Kind as Active, linked selection, shortest routes and all incoming/outgoing handles. Same Kind follows the eligible active element, even when it was unselected. Direct Edit clicks freely mix nodes, handles and segments; Shift adds/toggles. Alt-click cycles coincident refs/subpaths; Alt+Shift cycles and adds. Plain re-click keeps the drag target. Invert uses selected kind families (both handle sides), defaulting to nodes/handles when empty; explicit Object-family inversion stays within Edit scope. Named All Nodes/Handles/Segments/Subpaths retains bulk selection.

Point at an element and press **L** to add that kind within its connected subpath; **Shift+L** subtracts. **Ctrl-click an anchor** adds the shortest inclusive route from the selected active anchor and makes the clicked node the next chain endpoint. Another component starts a new chain. Closed-path ties follow source-forward order; no route gesture starts a drag.

Expand **Selection patterns** to choose Nodes, Incoming or Outgoing handles. Odd/Even and Every Nth replace selection across scope, restarting at each subpath. Positions are one-based owning-anchor ordinals; absent handles do not shift phase. Starting At wraps modulo N. Incoming/outgoing are separate kinds, and actual collapsed handles count.

Format, **187 tests**, strict Clippy and build pass. Brief native checks verified pattern counts, linked/routes, overlap handling, unchanged source/dirty/history/redo, and native SpinButton text undo/Tab. Normal light 1440×1000 and dark 18pt 600×800 used private Sway/software Wayland. Both apps exited normally; the launch-namespace check found all 12 owned PIDs and private sockets absent. These are scoped checks, not full-goal acceptance. Hide/reveal/focus/frame remains next required work.

Synthetic GPL-3.0-or-later [fixture.svg](fixture.svg).

[![Odd nodes](odd-nodes.png)](odd-nodes.png)

[![Closed route](closed-route.png)](closed-route.png)

[![Every Nth](every-nth.png)](every-nth.png)

[![Dark incoming pattern](dark-incoming-pattern.png)](dark-incoming-pattern.png)
