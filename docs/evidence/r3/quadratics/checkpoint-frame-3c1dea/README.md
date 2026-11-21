# R3D one-line frame-margin checkpoint — native pending

Executable SHA-256: `3c1dea788f1cd34c9373cea1c43d68b8123fa1d2ce8dde0bcd601eeaddfb0dfe`.

`crates/bezziator-app/src/quadratics.rs` SHA-256: `bd02dd4d9746ab2044e9b1a79b4be0ec24cfa6b4de0d1442c38e43ba71d01335`.

[The complete runtime diff](layout.diff) changes **one line**: proposal/receipt parent-height reserve 48→64. A 600×800 parent now requests 568×736 instead of 568×752. Width, pinned summary, scrolled explanation/certificate/rows, default Cancel and all input/focus/worker/owner/certificate/Session/receipt semantics remain unchanged. No resources, dependencies, fixtures or other runtime source changed.

The parent’s fresh c33 native run found the explanation/row and expanded certificate readable at600×800 dark18pt, but its exact Sway tree placed the server decoration at y=-3 (27px high), above the actual output. This is the concrete reason for 16px more frame allowance. Those parent-owned native artifacts are not altered or copied by this pure checkpoint; inspection/content fit alone does not establish stage acceptance. **Revised native/frame fit remains pending.** No GUI was launched by the writer.

[Commands](commands.json) and four logs retain format, **139 tests (core 8, SVG 62, Session 46, app 23)**, strict Clippy and build PASS. [52 selected input hashes](source-checks.json) include [33 runtime inputs](runtime-inputs.json). [Prior selected hashes](prior-source-checks.json) pin the immutable [c33 checkpoint](../checkpoint-layout-c33d4e/README.md); only quadratics.rs differs. The before side of the diff is reverse-patched from the new source and SHA-verified byte-identical to the recorded c33 source preimage. The original [2a checkpoint](../checkpoint-2a2016/README.md) stays immutable. These are selected project inputs, not every external toolchain/system input.

[The exact current-state preservation baseline](preservation-baseline.json) SHA-256 is `1310726ad57d14a45e74d77bfc1c32f82e2d63d4aa25483ab1e6336198d25866`. [The receipt](preservation.json) records all **1007 protected paths unchanged**, including the old 2a/c33 evidence. It does not reconstruct missing historical `/tmp` baselines or captures. Binary bytes remain in ignored build output.

Run `python3 audit.py` for portable retained-artifact checks, or add `--current-source /absolute/path/to/Bezziator` to compare live source/binary/protected paths with this historical freeze. Run `sha256sum -c checks.sha256` from this directory for all new hashes. Default audit does not access original runtime roots, query processes or replay GUI. Current-source matching is expected to cease after later authorized work.

No R3D/R3 completion, native/human/GNOME/Mutter/hardware/performance/full-goal acceptance is claimed.
