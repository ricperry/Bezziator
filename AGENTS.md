# Bezziator agent instructions

## Scope and current state

Bezziator is being redesigned as a standalone Rust GTK4 path and node editor and reference implementation, with Blender editing conventions and Inkscape-compatible SVG documents. Its editing features are intended for possible adoption as a coherent replacement for Inkscape’s path and node tools; it is not a replacement for Inkscape as a whole. Keep the document shell limited to safe path work and the editing core independent of it. See [GOAL.md](GOAL.md) for the authoritative implementation objective, activated by the user on 2026-10-21. At activation the active root contained a **prepared specification, not a Rust application**. R1 now contains three pure Rust geometry/SVG/session library crates; see [docs/R1_CORE.md](docs/R1_CORE.md) for actual APIs and limits. R2 now adds a real native GTK application; see [docs/R2_NATIVE.md](docs/R2_NATIVE.md) for current implementation and verification limits. The bounded R3A local file foundation has pure-test and native file-flow evidence; R3 overall remains open; see [docs/R3_FILES.md](docs/R3_FILES.md). The web implementation is historical material in `archive/web-prototype/`; do not treat its architecture, shortcuts, or limitations as the new contract.

Read [ProgressTracker.md](ProgressTracker.md), [docs/DESIGN_SPEC.md](docs/DESIGN_SPEC.md), and the relevant contracts before work. The activated goal authorizes staged local implementation and verification through R6 without repeated routine stage permission. Keep work within the current coherent stage; stage completion requires its acceptance criteria and recorded evidence, not merely passing unit tests.

## Working rules

- Inspect current Git state and relevant code/docs before editing. Preserve unrelated changes and user artwork. Do not modify archived implementation while building its replacement.
- Make the smallest coherent change. Keep geometry and document truth outside GTK/rendering. Use finite double precision and stable identities; native SVG is the primary document.
- Preserve unsupported SVG content. Plain SVG export is separate from native Save. See [SVG_COMPATIBILITY.md](docs/SVG_COMPATIBILITY.md).
- Use Blender defaults where applicable; preserve native GTK text input and focus traversal. See [INTERACTION_MODEL.md](docs/INTERACTION_MODEL.md) and [SHORTCUTS.md](docs/SHORTCUTS.md).
- Target Fedora, GNOME/Wayland, and AMD hardware with a complete CPU path. Use native GTK4 without libadwaita; follow the sister-app references in [UI_REFERENCE.md](docs/UI_REFERENCE.md).
- Verify core behavior with focused tests and UI/graphics changes by running the native application and inspecting rendered output. Report environment limits. Never operate the user's personal browser session; browser work requires verified agent-owned isolation.
- Do not commit, push, publish, deploy, delete implementations, or take destructive actions without explicit authorization. The archive move already authorized in the rewrite preparation does not authorize further deletion.

## Delegation

Delegate substantive research and writing/implementation by default. Keep one writing agent per project at a time; give reviewers read-only scope. All spawned agents use `gpt-6.1-sol`. Default reasoning is `medium`; increase only when the task benefits after diagnosing context/tool/code failures. Do not change the parent model or user-level configuration.

On collaboration surfaces where full-history forks inherit the parent model, use `fork_turns="none"`, explicitly request `model="gpt-6.1-sol"` and appropriate reasoning, and supply bounded context. Distinguish requested routing from verified runtime identity. Custom role files describe purpose and omit model/effort pins.

## Canonical contracts and scoped skills

| Work | Read |
| --- | --- |
| Ownership, transactions, crates | [ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| Handles, topology, tolerances | [GEOMETRY.md](docs/GEOMETRY.md); `.agents/skills/geometry-editing/SKILL.md` |
| Native window, input, focus | [UI_REFERENCE.md](docs/UI_REFERENCE.md); `.agents/skills/gtk-workflow/SKILL.md` |
| SVG preservation and Inkscape | [SVG_COMPATIBILITY.md](docs/SVG_COMPATIBILITY.md); `.agents/skills/inkscape-roundtrip/SKILL.md` |
| Stage scope and verification | [ROADMAP.md](docs/ROADMAP.md), [VALIDATION.md](docs/VALIDATION.md) |
| Codex configuration discovery | [CODEX.md](docs/CODEX.md) |

The root Cargo workspace contains `bezziator-core`, `bezziator-svg`, `bezziator-session` and the real `bezziator-app` GTK host. Run `cargo fmt --check`, `cargo test --offline --workspace`, `cargo clippy --offline --workspace --all-targets -- -D warnings`, and `cargo build --offline --workspace` for relevant changes. Offline runs need cached pinned dependencies. The R0 probe is excluded from the workspace. Keep native runtime/interoperability checks separate from pure tests.
