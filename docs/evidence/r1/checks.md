# R1 technical checks — 2026-10-21

Environment: Fedora44, Rust/Cargo1.97.1. Root working-tree code and original fixtures are identified by [checks.sha256](checks.sha256); no commit was created.

| Command (repository root) | Actual result |
| --- | --- |
| `cargo fmt --check` | PASS |
| `cargo test --offline --workspace` | PASS:30 tests (core4, SVG15, session11); doc tests0. Includes accepted XML depth256 / rejected257. |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | PASS |
| `cargo build --offline --workspace` | PASS |
| `cargo metadata --offline --format-version 1` | PASS; inventory records15 resolved package manifests,12 from registry, exact versions/licenses and available notice hashes. |

Independent parent verification passed all four final commands with the complete30-test suite after the depth-stack change. The read-only geometry reviewer independently ran a disposable harness asserting five regressions:±360 nested-object no-op, whole-object overflow rejection, partial/whole lost-motion rejection and unchanged source/revision/history/selection/dirty state. None of this is human acceptance.

Two failures found during construction were fixed and covered by regressions: recursive semantic parsing exhausted the small test stack for deep XML (now preflight plus bounded-stack parsing); source rewrites needed to retain effective implicit-command context and numeric token boundaries. Numerical review also found identity conjugation noise, candidate-control overflow and rounded-away nonzero motion; these now fail safely or preserve exact identity.

No GTK/renderer/desktop application or Inkscape round-trip was run for R1. Root artwork, archive, GOAL and configuration preservation are separate hash checks owned by the parent. The R0 evidence directory remains unchanged. See [R1 core](../../R1_CORE.md) for API preconditions, implemented scope and remaining uncertainty.
