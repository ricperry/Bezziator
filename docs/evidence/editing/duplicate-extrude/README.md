# Duplicate and endpoint extrusion

Use **Shift+D / Duplicate then Move** from the canvas, F3 or the Topology inspector. Object selection copies paths; Edit selection copies subpaths, connected segment runs, node-selected edges and remaining isolated nodes. Higher owners prevent duplicate copies. Each source object produces one sibling retaining its style/transform context and selected compound pieces. Uncovered handles need a selected owning node or curve. Newly cut Automatic/pair behavior adapts without moving copied controls; identity-bearing child payloads remain unsupported.

**E / Extrude Endpoints then Move** extends every selected open line/cubic endpoint, including both ends across multiple objects/subpaths. A singleton extends once. Covered actual handles are accepted with explicitly selected endpoint nodes, including ordinary A selection when every node is an endpoint. Interior nodes, uncovered handles and unsupported mixed refs reject the entire command. Connections use straight Vector controls.

Both commands enter existing Move: type components/axes, Enter/LMB confirms, Esc/RMB or focus interruption restores the exact capture. Even zero Move commits changed topology once. Undo/redo, native Save and checkpoints use the same history. Native fields retain text undo/Tab. Narrow inspector actions return to canvas.

Format, **231 tests**, strict Clippy and build pass. Incremental private Sway checks covered Duplicate on build1f9d (normal 1440×1000) and E on final010d (dark18pt 600×800): cancel/zero/numeric/undo/redo, inspector/text isolation, actual Save/reopen and preserved IDs/modes/geometry/style. These are scoped checks, not full-goal acceptance. Chain-strip/disconnected-node extrusion and the remaining topology tools stay required. All five apps exited normally; owned helpers and private sockets were verified absent.

[Before](before.svg) · [Saved duplicate](duplicate.svg) · [Saved extrusion](extrude.svg). Synthetic fixtures/examples are GPL-3.0-or-later.

[![Edit duplication](duplicate-edit-result.png)](duplicate-edit-result.png)

[![Narrow endpoint extrusion](extrude-narrow-result.png)](extrude-narrow-result.png)
